//! The repositories against a tenant database.

use laravel::testing::prelude::*;

use crate::domains::organization::{PlaceRepository, Ports, ports};
use crate::testing::fixtures::{add_branch, create, in_tenant};

#[laravel::test(app = create)]
async fn branches_are_the_tenants_own_whose_company_is_in_use(_app: Application) {
    add_branch("maju-jaya", "Maju", "Surabaya", false);
    add_branch("maju-jaya", "Maju", "Jakarta", false);
    add_branch("maju-jaya", "Lama", "Bogor", true);
    add_branch("sentosa", "Sentosa", "Medan", false);

    let found = in_tenant("maju-jaya", async || ports().places().branches().await.unwrap()).await;

    let names: Vec<_> = found
        .iter()
        .map(|branch| (branch.company.as_str(), branch.name.as_str()))
        .collect();
    assert_eq!(names, [("Maju", "Jakarta"), ("Maju", "Surabaya")]);
}
