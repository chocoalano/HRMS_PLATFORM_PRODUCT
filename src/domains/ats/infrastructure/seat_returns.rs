//! What becomes of a requisition's seat when the employee records say someone taken on never
//! started.

use crate::domains::ats::application::services::manage_requisitions;
use crate::domains::employees::NoShows;
use crate::domains::organization::Answering;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

pub struct SeatReturns;

impl NoShows for SeatReturns {
    fn never_started<'a>(&'a self, tenant: &'a Tenant, actor: Option<&'a User>, employee_id: u64) -> Answering<'a, ()> {
        let ports = crate::domains::ats::ports();

        Box::pin(async move { manage_requisitions::return_seat(&ports, tenant, actor, employee_id).await })
    }
}
