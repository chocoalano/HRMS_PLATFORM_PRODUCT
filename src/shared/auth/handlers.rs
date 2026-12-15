//! Signing in, and the page before it.

pub mod sessions {
    use laravel::http::Redirect;

    /// People sign in at the SSO platform, so the login page only sends them there.
    #[laravel::auth::page(login)]
    pub async fn login() -> Redirect {
        Redirect::to("/auth/sso-sas/redirect")
    }
}

pub mod welcomes {
    use laravel::auth::Auth;
    use laravel::http::{IntoResponse, Redirect, Response};
    use laravel::inertia::{self, props};
    use laravel::prelude::Session;

    use crate::shared::auth::User;

    /// Where `sso-sas` flashes why the platform refused a sign-in.
    const SIGN_IN_ERROR: &str = "sso_sas.error";

    /// The page a guest lands on, also after signing out or a refused sign-in: the history of whoever
    /// used the browser before is cleared, so the back button cannot bring their pages back.
    pub async fn show(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
        if auth.check().await? {
            return Ok(Redirect::to("/dashboard").into_response());
        }
        inertia::clear_history()?;

        Ok(inertia::render(
            "Welcome",
            props! {
                sign_in_error => sign_in_error(&session),
            },
        )
        .into_response())
    }

    /// Why the last sign-in did not go through, in words for the person. The platform's code itself is
    /// never shown.
    fn sign_in_error(session: &Session) -> Option<&'static str> {
        let code: String = session.get(SIGN_IN_ERROR)?;

        Some(match code.as_str() {
            "access_denied" => {
                "Masuk dibatalkan, atau akun Anda belum diberi akses ke aplikasi ini. Hubungi admin organisasi Anda."
            }
            _ => "Masuk tidak berhasil. Coba lagi, atau hubungi admin organisasi Anda bila masalahnya berlanjut.",
        })
    }
}
