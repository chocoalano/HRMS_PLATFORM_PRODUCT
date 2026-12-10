use laravel::auth::Authenticate;
use laravel::http::middleware::CacheHeaders;
use laravel::prelude::*;
use laravel::routing::resource;
use sso_sas::Verify;

use crate::http::handlers::{
    dashboards, employee_accounts, employee_exports, employee_import_templates, employee_imports, employees, people,
    profiles, sessions, welcomes, workspaces,
};
use crate::http::middleware::{resolve_workspace, share_auth};
use crate::models::User;

pub fn routes(route: &mut Router) {
    route.get("/", welcomes::show);
    route.get("/login", sessions::login);

    // What a signed-in person sees is theirs alone: no browser keeps a copy once they sign out.
    let signed_in = (
        Authenticate,
        Verify::<User>::new(),
        share_auth,
        CacheHeaders::new().private().no_store(),
    );
    route.middleware(signed_in).group(|route| {
        route.get("/workspaces", workspaces::index);
        route.post("/workspace", workspaces::store);

        // Everything below works on a tenant's data, so it needs the tenant the platform allows.
        route.middleware(resolve_workspace).group(|route| {
            route.get("/dashboard", dashboards::show);

            resource!(employees);
            route.put("/employees/{employee}/account", employee_accounts::update);
            route.delete("/employees/{employee}/account", employee_accounts::destroy);

            route.get("/employee-exports", employee_exports::index);
            route.get("/employee-imports/create", employee_imports::create);
            route.post("/employee-imports", employee_imports::store);
            route.get("/employee-import-templates", employee_import_templates::index);

            route.get("/people", people::index);
            route.get("/people/{user}/edit", people::edit);
            route.put("/people/{user}", people::update);

            route.get("/profile", profiles::show);
            route.put("/profile", profiles::update);
        });
    });

    route.fallback(async || laravel::abort(404));
}
