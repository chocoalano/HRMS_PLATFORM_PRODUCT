//! Sending a batch to the server's signed address for machines.

use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::Sha256;

use crate::config::Config;
use crate::{Result, Tap};

/// The most the server takes at once.
pub const BATCH: usize = 500;
/// The longest to wait between tries.
pub const LONGEST_WAIT: Duration = Duration::from_secs(300);

/// A batch ready to post: where to, with what, and the headers that sign it.
pub struct Signed {
    pub path: String,
    pub timestamp: String,
    pub signature: String,
    pub body: String,
}

/// Signs the batch as of `now`, which the server holds to within five minutes of its own clock.
pub fn sign(config: &Config, taps: &[Tap], now: i64) -> Result<Signed> {
    let punches: Vec<serde_json::Value> = taps
        .iter()
        .map(|tap| {
            let mut punch = serde_json::json!({ "pin": tap.pin, "at": tap.at });
            if !tap.direction.is_empty() {
                punch["direction"] = tap.direction.clone().into();
            }

            punch
        })
        .collect();
    let body = serde_json::json!({ "tenant": config.tenant, "punches": punches }).to_string();
    let mut mac = Hmac::<Sha256>::new_from_slice(config.secret.as_bytes())?;
    mac.update(format!("{now}.{body}").as_bytes());
    let signature = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    Ok(Signed {
        path: format!("/api/v1/hrms/attendance/machines/{}/punches", config.machine_id),
        timestamp: now.to_string(),
        signature,
        body,
    })
}

/// What the server said became of a batch.
#[derive(Debug, Default, Deserialize)]
pub struct Answer {
    pub accepted: u32,
    pub duplicate: u32,
    pub ignored: u32,
    pub rejected: Vec<Rejected>,
}

#[derive(Debug, Deserialize)]
pub struct Rejected {
    /// Which of the batch, counted from 1.
    pub line: usize,
    pub reason: String,
}

#[derive(Debug)]
pub enum Outcome {
    Taken(Answer),
    /// The server could not be reached or is busy: the same batch is worth sending again soon.
    Unreachable(String),
    /// The server will not have it until something is put right: the key, the machine, the clock.
    Refused(String),
}

pub fn client() -> Result<reqwest::Client> {
    // Ring builds with a plain C compiler on the office computers this runs on; rustls now prefers a
    // provider that needs more. Already installed when a second client is made.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("attendance-connector/", env!("CARGO_PKG_VERSION")))
        // A redirect would send the taps somewhere the configuration did not name.
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

pub async fn send(client: &reqwest::Client, config: &Config, taps: &[Tap], now: i64) -> Result<Outcome> {
    let signed = sign(config, taps, now)?;
    let url = format!("{}{}", config.server.trim_end_matches('/'), signed.path);
    let sent = client
        .post(url)
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .header("x-hrms-timestamp", signed.timestamp)
        .header("x-hrms-signature", signed.signature)
        .body(signed.body)
        .send()
        .await;
    let response = match sent {
        Ok(response) => response,
        Err(error) => return Ok(Outcome::Unreachable(error.to_string())),
    };
    let status = response.status();
    let text = match response.text().await {
        Ok(text) => text,
        Err(error) => return Ok(Outcome::Unreachable(error.to_string())),
    };
    if status.is_success() {
        return Ok(match serde_json::from_str(&text) {
            Ok(answer) => Outcome::Taken(answer),
            Err(_) => Outcome::Refused(format!("jawaban server tidak dikenali ({status})")),
        });
    }
    let said = format!("{status}: {}", text.chars().take(200).collect::<String>());

    Ok(if status.is_server_error() || [408, 429].contains(&status.as_u16()) {
        Outcome::Unreachable(said)
    } else {
        Outcome::Refused(said)
    })
}

/// How long to wait after the `failures`th failure in a row: one second, doubling, to five minutes.
pub fn backoff(failures: u32) -> Duration {
    let seconds = 1_u64.checked_shl(failures.saturating_sub(1)).unwrap_or(u64::MAX);

    Duration::from_secs(seconds).min(LONGEST_WAIT)
}
