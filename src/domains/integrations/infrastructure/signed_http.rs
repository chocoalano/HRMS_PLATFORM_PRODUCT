//! Signed calls over HTTP. The call goes where the address says and nowhere else: no redirect is
//! followed, which would carry the signed body to a host nobody configured; the wait is ten seconds;
//! and in production the address the name resolves to is checked, then pinned, so that a name cannot
//! lead into the platform's own network.

use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

use laravel::http::client::{self, reqwest};
use laravel::stream::TryStreamExt;
use laravel::time::ToSpan;
use url::{Host, Url};

use crate::domains::integrations::application::ports::Call;
use crate::domains::integrations::domain::policies::{
    ANSWER_SECONDS, EVENT_HEADER, KEY_HEADER, SIGNATURE_HEADER, TIMESTAMP_HEADER, is_public, signature,
};
use crate::domains::integrations::domain::{Answer, PREVIOUS_SIGNATURE_HEADER, Signed, Silence};
use crate::shared::events::CORRELATION_HEADER;

/// The most of an answer a use case gets to read, and the most that is taken off the wire.
const ANSWER_LIMIT: usize = 256 * 1024;

pub struct SignedHttp {
    /// In production, an address inside the platform's network is refused.
    pub strict: bool,
}

impl SignedHttp {
    /// The address to connect to, when the name has to be checked: all it resolves to must be
    /// public. `None` when there is nothing to pin.
    async fn pinned(&self, url: &Url) -> Result<Option<(String, SocketAddr)>, Silence> {
        if !self.strict {
            return Ok(None);
        }
        let port = url.port_or_known_default().unwrap_or(443);
        match url.host() {
            Some(Host::Ipv4(ip)) => is_public(ip.into()).then_some(None).ok_or(Silence::Forbidden),
            Some(Host::Ipv6(ip)) => is_public(ip.into()).then_some(None).ok_or(Silence::Forbidden),
            Some(Host::Domain(name)) => {
                let name = name.to_owned();
                let asked = name.clone();
                let found = laravel::task::spawn_blocking(move || {
                    (asked.as_str(), port)
                        .to_socket_addrs()
                        .map(Iterator::collect::<Vec<_>>)
                })
                .await;
                let Ok(Ok(addresses)) = found else {
                    return Err(Silence::Unreachable);
                };
                if addresses.is_empty() {
                    return Err(Silence::Unreachable);
                }
                if addresses.iter().any(|address| !is_public(address.ip())) {
                    return Err(Silence::Forbidden);
                }

                Ok(Some((name, addresses[0])))
            }
            None => Err(Silence::Unreachable),
        }
    }

    /// Sends a call that is signed already.
    pub async fn deliver(&self, address: &str, call: &Call<'_>) -> Result<Answer, Silence> {
        self.deliver_rotating(address, call, None).await
    }

    /// `deliver`, with the signature of a secret that was just replaced beside the new one, so that
    /// a receiver can change over.
    pub async fn deliver_rotating(
        &self,
        address: &str,
        call: &Call<'_>,
        previous: Option<&str>,
    ) -> Result<Answer, Silence> {
        let Ok(url) = Url::parse(address) else {
            return Err(Silence::Unreachable);
        };
        let pinned = self.pinned(&url).await?;

        let mut request = client::post(url.as_str())
            .configure_transport(move |transport| {
                let transport = transport
                    // A streamed answer is otherwise timed chunk by chunk, and could trickle on.
                    .timeout(Duration::from_secs(ANSWER_SECONDS.unsigned_abs()))
                    .redirect(reqwest::redirect::Policy::none())
                    .retry(reqwest::retry::never());
                match &pinned {
                    Some((name, address)) => transport.resolve(name, *address),
                    None => transport,
                }
            })
            .header(EVENT_HEADER, call.event)
            .header(TIMESTAMP_HEADER, call.timestamp)
            .header(SIGNATURE_HEADER, call.signature)
            .header(KEY_HEADER, call.key)
            .timeout(ANSWER_SECONDS.seconds());
        if let Some(id) = call.correlation_id {
            request = request.header(CORRELATION_HEADER, id);
        }
        if let Some(previous) = previous {
            request = request.header(PREVIOUS_SIGNATURE_HEADER, previous);
        }

        // Read as it arrives: the other end decides how long its answer is, not what is held of it.
        let response = request
            .body(call.body.to_owned(), "application/json")
            .stream()
            .await
            .map_err(|error| silence(&error))?;
        let status = response.status().as_u16();
        let mut chunks = response.chunks();
        let mut kept = Vec::new();
        while kept.len() < ANSWER_LIMIT {
            let Some(chunk) = chunks.try_next().await.map_err(|error| silence(&error))? else {
                break;
            };
            kept.extend_from_slice(&chunk[..chunk.len().min(ANSWER_LIMIT - kept.len())]);
        }

        Ok(Answer {
            status,
            body: String::from_utf8_lossy(&kept).into_owned(),
        })
    }

    /// Signs the body with the secret and sends it.
    pub async fn post(&self, signed: &Signed<'_>) -> Result<Answer, Silence> {
        let timestamp = laravel::now().timestamp().as_second().to_string();
        let sealed = signature(signed.secret, &timestamp, signed.body.as_bytes());

        self.deliver(
            signed.url,
            &Call {
                event: signed.event,
                key: signed.key,
                body: signed.body,
                timestamp: &timestamp,
                signature: &sealed,
                correlation_id: signed.correlation_id,
            },
        )
        .await
    }
}

fn silence(error: &client::Error) -> Silence {
    if error.is_timeout() {
        Silence::TimedOut
    } else {
        Silence::Unreachable
    }
}
