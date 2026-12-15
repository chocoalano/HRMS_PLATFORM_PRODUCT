//! Every address the employees frontend asks for is one the router answers.

use crate::testing::fixtures as common;

use laravel::testing::prelude::*;

/// The paths of `api/routes.ts`, with `1` where an id goes and no query.
fn addresses() -> Vec<String> {
    let source = include_str!("../../../../resources/js/domains/employees/api/routes.ts");
    let (_, routes) = source.split_once("employeeRoutes = {").expect("the route list");

    routes
        .split(['\'', '`'])
        .filter(|part| part.starts_with('/'))
        .map(|path| path.split('?').next().unwrap_or_default().replace("${id}", "1"))
        .collect()
}

#[laravel::test(app = common::create)]
async fn every_address_the_pages_use_is_routed(app: Application) {
    let addresses = addresses();
    assert!(addresses.len() >= 14, "read too few: {addresses:?}");

    for address in addresses {
        // A guest is turned away, but only from a route that exists: `405` is one for another method.
        let status = app.get(address.clone()).await.status();
        assert_ne!(status.as_u16(), 404, "{address} is not routed");
    }
}
