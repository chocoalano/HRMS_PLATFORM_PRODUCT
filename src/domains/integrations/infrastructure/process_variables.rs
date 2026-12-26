//! The process's environment, for secrets kept there. It answers for integration variables alone,
//! whatever it is asked; whose they are is for the caller to have judged by the tenant's prefix.

use std::collections::HashMap;

use crate::domains::integrations::application::ports::Variables;
use crate::domains::integrations::domain::secret_ref::env_family_ok;

pub struct ProcessVariables {
    /// Read instead of the process's environment, which a test can't set.
    pub given: Option<HashMap<String, String>>,
}

impl Variables for ProcessVariables {
    fn variable(&self, name: &str) -> Option<String> {
        if !env_family_ok(name) {
            return None;
        }
        match &self.given {
            Some(given) => given.get(name).cloned(),
            None => std::env::var(name).ok(),
        }
    }
}
