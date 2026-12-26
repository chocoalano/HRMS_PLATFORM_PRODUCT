//! The names of the people the platform knows.

use std::collections::HashMap;

use crate::domains::integrations::application::ports::People;
use crate::shared::auth::User;

pub struct PlatformPeople;

impl People for PlatformPeople {
    async fn names(&self, subs: &[String]) -> laravel::Result<HashMap<String, String>> {
        if subs.is_empty() {
            return Ok(HashMap::new());
        }
        let found = User::query()
            .filter(User::sub.is_in(subs.to_vec()) & User::deleted_at.is_null())
            .get()
            .await?;

        Ok(found.into_iter().map(|user| (user.sub, user.name)).collect())
    }
}
