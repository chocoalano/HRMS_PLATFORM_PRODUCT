//! Who an access token belongs to, as the platform says right now. Other systems call with a token
//! instead of signing in, so there is no session to remember them by.

use laravel::config::Section;
use laravel::http::client::{self, reqwest};
use laravel::time::ToSpan;
use serde_json::Value;
use sso_sas::{Identity, SsoConfig};

/// The platform's client of the phone application. A phone keeps no secret, so it cannot be the
/// client this application signs people in with, and its tokens are taken at the API as well.
#[derive(Clone, Section)]
pub struct Mobile {
    #[env("SSO_MOBILE_CLIENT_ID")]
    pub client_id: Option<String>,
}

/// Why a token gets no answer.
#[derive(Debug)]
pub enum Refusal {
    /// The platform does not vouch for it, or it was issued to another application.
    Unauthenticated,
    /// The platform could not be asked, or did not make sense.
    Unavailable,
}

pub async fn identify(token: &str) -> Result<Identity, Refusal> {
    let config = laravel::config();
    let sso = config.section::<SsoConfig>();
    let response = client::get(format!("{}/api/oauth/userinfo", sso.base()))
        // A redirect could hand the token to a host nobody configured.
        .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
        .token(token)
        .timeout(10.seconds())
        .await
        .map_err(|_| Refusal::Unavailable)?;
    match response.status().as_u16() {
        200 => {}
        401 | 403 => return Err(Refusal::Unauthenticated),
        _ => return Err(Refusal::Unavailable),
    }

    let claims: Value = response.json().map_err(|_| Refusal::Unavailable)?;
    let phone = config.section::<Mobile>().client_id.as_deref();
    let ours = claims["aud"]
        .as_str()
        .is_some_and(|audience| audience == sso.client_id || (!audience.is_empty() && Some(audience) == phone));
    if !ours {
        return Err(Refusal::Unauthenticated);
    }
    let text = |claim: &str| claims[claim].as_str().map(str::to_owned);

    Ok(Identity {
        sub: text("sub").filter(|sub| !sub.is_empty()).ok_or(Refusal::Unavailable)?,
        name: text("name"),
        email: text("email"),
        email_verified: claims["email_verified"].as_bool().unwrap_or(false),
        tenants: serde_json::from_value(claims["tenants"].clone()).unwrap_or_default(),
    })
}
