//! Every route that reaches a tenant's data works out the tenant first, from what the platform
//! allows. A route added outside that group fails here.

use crate::testing::fixtures::create;
use laravel::testing::prelude::*;
use serde_json::Value;

/// Open to anyone: signing in, the page before it, what the platform and the framework post signed,
/// and the `404` for everything else.
const PUBLIC: [&str; 12] = [
    "/",
    "/login",
    "/auth/sso-sas/redirect",
    "/auth/sso-sas/callback",
    "/auth/sso-sas/home",
    "/auth/sso-sas/logout",
    "/api/sso-sas/backchannel-logout",
    "/api/sso-sas/events",
    "/api/v1/hrms/integrations/webhooks/{provider}",
    // An attendance machine has no account: it signs what it sends with its own secret.
    "/api/v1/hrms/attendance/machines/{machine}/punches",
    "/_workflow/resume",
    "/{fallback}",
];
/// For someone signed in who has not chosen a tenant yet.
/// What a kiosk calls, admitted by its own token before anything is read.
const KIOSK: [&str; 2] = ["/api/v1/hrms/kiosk", "/api/v1/hrms/kiosk/punches"];
const BEFORE_A_TENANT: [&str; 2] = ["/workspaces", "/workspace"];

#[laravel::test(app = create)]
async fn every_data_route_resolves_the_tenant_behind_a_verified_sign_in(app: Application) {
    let listed = app.command("route:list --json -v").await;
    listed.assert_successful();
    let routes: Vec<Value> = serde_json::from_str(listed.output()).expect("the route list");
    assert!(routes.len() > 30, "read too few: {}", routes.len());

    let mut unguarded = Vec::new();
    for route in &routes {
        let uri = route["uri"].as_str().unwrap();
        if PUBLIC.contains(&uri) {
            continue;
        }
        let through: Vec<&str> = route["middleware"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let has = |name: &str| through.iter().any(|middleware| middleware.contains(name));
        // The API has no session: the token stands for the sign-in, and is throttled.
        // Nor has a machine that sends on its own: its serial number admits it, and it is throttled.
        // Nor has a kiosk: its own token admits it, and it is throttled.
        let needed: &[&str] = if uri.starts_with("/iclock/") || KIOSK.contains(&uri) {
            &["Throttle"]
        } else if uri.starts_with("/api/v1/hrms/support/") {
            // The platform's support staff: an order the platform signed stands for the sign-in.
            &["verify_support_call", "Throttle"]
        } else if uri.starts_with("/api/v1/hrms/") {
            &["resolve_bearer_workspace", "Throttle"]
        } else if BEFORE_A_TENANT.contains(&uri) {
            &["Authenticate", "Verify", "CacheHeaders"]
        } else {
            &["Authenticate", "Verify", "CacheHeaders", "resolve_workspace"]
        };
        for name in needed {
            if !has(name) {
                unguarded.push(format!("{uri} is not behind {name}"));
            }
        }
    }

    assert!(unguarded.is_empty(), "{}", unguarded.join("\n"));
}

/// An access token must not open the support route, and an order must not open any other: the two
/// groups share nothing.
#[laravel::test(app = create)]
async fn the_support_route_takes_orders_and_no_access_token(app: Application) {
    let listed = app.command("route:list --json -v").await;
    let routes: Vec<Value> = serde_json::from_str(listed.output()).expect("the route list");

    let mut seen = 0;
    for route in &routes {
        let uri = route["uri"].as_str().unwrap();
        let through: Vec<&str> = route["middleware"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let has = |name: &str| through.iter().any(|middleware| middleware.contains(name));
        if uri.starts_with("/api/v1/hrms/support/") {
            seen += 1;
            assert!(!has("resolve_bearer_workspace"), "{uri} takes an access token");
        } else if has("verify_support_call") {
            panic!("{uri} takes a support order and is not a support route");
        }
    }
    assert_eq!(seen, 1, "one support route");
}
