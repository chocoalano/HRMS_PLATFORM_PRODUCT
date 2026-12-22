//! Whoever the application registered to hear of someone who will not come after all.

use crate::domains::employees::application::ports::NoShows;
use crate::domains::organization::Answering;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

pub struct RegisteredNoShows;

impl NoShows for RegisteredNoShows {
    fn never_started<'a>(&'a self, tenant: &'a Tenant, actor: Option<&'a User>, employee_id: u64) -> Answering<'a, ()> {
        Box::pin(async move {
            let registered = laravel::resolve::<dyn NoShows>().await?;
            registered.never_started(tenant, actor, employee_id).await
        })
    }
}
