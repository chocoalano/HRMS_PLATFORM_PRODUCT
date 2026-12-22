//! Where the secret that signs a subscription's deliveries is: kept sealed, or in a variable of the
//! process. Only variables with the integration prefix may be named, or a tenant could have the
//! platform sign with its own keys and compare.

use std::fmt;

use super::policies::{SECRET_MIN, secret_ok};

pub const ENV_PREFIX: &str = "HRMS_INTEGRATION_";
pub const ENV_NAME_MAX: usize = 100;
/// How a reference to a variable is written.
const ENV_MARK: &str = "env:";

#[derive(Clone, PartialEq, Eq)]
pub enum SecretRef {
    Sealed(String),
    Env(String),
}

impl fmt::Debug for SecretRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sealed(_) => formatter.write_str("Sealed([redacted])"),
            Self::Env(name) => formatter.debug_tuple("Env").field(name).finish(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretRefusal {
    /// Shorter than what may sign, or longer than what is kept.
    Weak,
    /// Not a variable with the integration prefix.
    EnvName,
    /// The variable is not set.
    EnvMissing,
}

impl SecretRef {
    /// What a person typed: `env:NAME` names a variable, anything else is the secret itself.
    pub fn parse(input: &str) -> Result<Self, SecretRefusal> {
        let input = input.trim();
        match input.strip_prefix(ENV_MARK) {
            Some(name) if env_name_ok(name) => Ok(Self::Env(name.to_owned())),
            Some(_) => Err(SecretRefusal::EnvName),
            None if secret_ok(input) => Ok(Self::Sealed(input.to_owned())),
            None => Err(SecretRefusal::Weak),
        }
    }

    /// The secret to sign with, checked again each time: the name is judged and the length too.
    pub fn resolve(&self, variable: impl Fn(&str) -> Option<String>) -> Result<String, SecretRefusal> {
        let secret = match self {
            Self::Sealed(secret) => secret.clone(),
            Self::Env(name) if env_name_ok(name) => variable(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .ok_or(SecretRefusal::EnvMissing)?,
            Self::Env(_) => return Err(SecretRefusal::EnvName),
        };
        if secret.chars().count() < SECRET_MIN {
            return Err(SecretRefusal::Weak);
        }

        Ok(secret)
    }

    /// How it is stored.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Sealed(_) => "sealed",
            Self::Env(_) => "env",
        }
    }

    /// What a page may show: the variable's name, never a sealed secret.
    pub fn reference(&self) -> Option<String> {
        match self {
            Self::Sealed(_) => None,
            Self::Env(name) => Some(format!("{ENV_MARK}{name}")),
        }
    }
}

/// Whether a variable may be read for an integration.
pub fn env_name_ok(name: &str) -> bool {
    name.len() <= ENV_NAME_MAX
        && name.strip_prefix(ENV_PREFIX).is_some_and(|rest| {
            !rest.is_empty()
                && rest
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        })
}
