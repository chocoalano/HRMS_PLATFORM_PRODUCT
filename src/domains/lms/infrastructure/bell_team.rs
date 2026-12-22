//! People's bells.

use crate::domains::lms::application::ports::Team;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::notifications::{self, Notice};
use crate::shared::tenancy::Tenant;

pub struct BellTeam;

impl Team for BellTeam {
    async fn notify(
        &self,
        tenant: &Tenant,
        user_id: u64,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> laravel::Result<()> {
        let Some(account) = User::find(user_id).await? else {
            return Ok(());
        };

        notifications::deliver(tenant, &account.sub, &Notice { key, title, link }).await
    }

    async fn notify_keepers(
        &self,
        tenant: &Tenant,
        except: &[u64],
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> laravel::Result<()> {
        let notice = Notice { key, title, link };

        notifications::deliver_to_holders(tenant, permission::LMS_MANAGE, except, &notice).await
    }
}
