//! The process's environment, for secrets kept there. It answers for integration variables alone,
//! whatever it is asked.

use std::collections::HashMap;

use crate::domains::integrations::application::ports::Variables;
use crate::domains::integrations::domain::secret_ref::env_name_ok;

pub struct ProcessVariables {
    /// Read instead of the process's environment, which a test can't set.
    pub given: Option<HashMap<String, String>>,
}

impl Variables for ProcessVariables {
    fn variable(&self, name: &str) -> Option<String> {
        if !env_name_ok(name) {
            return None;
        }
        match &self.given {
            Some(given) => given.get(name).cloned(),
            None => std::env::var(name).ok(),
        }
    }
}
