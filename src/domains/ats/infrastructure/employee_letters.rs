//! The letter templates and the signature provider of the employee records.

use crate::domains::ats::application::ports::Letters;
use crate::domains::employees::{self, Ports as _, SignatureProvider as _, Template, manage_templates};
use crate::shared::tenancy::TenantScope;

pub struct EmployeeLetters;

impl Letters for EmployeeLetters {
    async fn templates(&self, scope: TenantScope) -> laravel::Result<Vec<Template>> {
        manage_templates::list(&employees::ports(), scope).await
    }

    fn provider(&self) -> &'static str {
        employees::ports().provider().name()
    }

    async fn hand_over(&self, title: &str, letter: &str) -> laravel::Result<String> {
        employees::ports().provider().send(title, letter).await
    }
}
