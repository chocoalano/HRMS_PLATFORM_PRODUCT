//! Who someone limited to branches may see.

use std::collections::HashSet;
use std::pin::Pin;

use crate::domains::organization::application::ports::{People, Ports};
use crate::domains::organization::domain::manager_on;
use crate::domains::organization::domain::repositories::{PlaceRepository, ReportingRepository};
use crate::shared::tenancy;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::branch_access::Audience;

pub struct BranchAudience;

impl Audience for BranchAudience {
    fn of<'a>(
        &'a self,
        scope: TenantScope,
        user_id: u64,
        branches: &'a [u64],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<HashSet<u64>>> + Send + 'a>> {
        Box::pin(async move {
            let ports = crate::domains::organization::ports();
            let people = ports.people().all(scope).await?;
            // Records from before the structure was set up name their branch in words.
            let names: HashSet<String> = ports
                .places()
                .branches()
                .await?
                .into_iter()
                .filter(|branch| branches.contains(&branch.id))
                .map(|branch| branch.name.to_lowercase())
                .collect();
            let me = people
                .iter()
                .find(|person| person.user_id == Some(user_id) && !person.has_left)
                .map(|person| person.id);
            let lines = ports.reporting().lines(scope).await?;
            let today = tenancy::today();

            Ok(people
                .iter()
                .filter(|person| {
                    let of_a_branch = match person.branch_id {
                        Some(id) => branches.contains(&id),
                        None => person
                            .branch
                            .as_ref()
                            .is_some_and(|name| names.contains(&name.to_lowercase())),
                    };

                    of_a_branch || Some(person.id) == me || me.is_some() && manager_on(&lines, person.id, today) == me
                })
                .map(|person| person.id)
                .collect())
        })
    }
}
