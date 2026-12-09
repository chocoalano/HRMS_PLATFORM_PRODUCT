use laravel::auth::Authenticate;
use laravel::prelude::*;
use sso_sas::Verify;

use crate::http::handlers::sessions;
use crate::models::User;

pub fn routes(route: &mut Router) {
    route.get("/", sessions::welcome);
    route.get("/login", sessions::login);

    route.middleware((Authenticate, Verify::<User>::new())).group(|route| {
        route.get("/dashboard", sessions::dashboard);
    });
}
