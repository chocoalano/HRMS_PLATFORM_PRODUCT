//! Where the secret that signs a subscription's deliveries is: kept sealed, or in a variable of the
//! process. Only variables that begin with the tenant's own prefix may be named, or a tenant could have
//! the platform sign with its own keys, or another tenant's, and compare.

use std::fmt;

use super::policies::{SECRET_MIN, secret_ok};

/// What every variable of an integration begins with, whichever tenant it is for.
pub const ENV_PREFIX: &str = "HRMS_INTEGRATION_";
pub const ENV_NAME_MAX: usize = 100;
/// Hexadecimal digits of a tenant's token: its platform id, which is a UUID, without the hyphens.
const TOKEN_DIGITS: usize = 32;

/// What the variables of one tenant begin with: `HRMS_INTEGRATION_<TOKEN>_`, the token being the 32
/// digits of the tenant's platform id in capitals. It is made from the id the platform gave, which
/// never changes, and not from a slug or a name, which do and which are optional. The token has one
/// length, so no tenant's prefix begins another's. Empty when the id is not a UUID: such a tenant has
/// no variable it may name.
pub fn tenant_prefix(sso_tenant_id: &str) -> String {
    let digits: String = sso_tenant_id
        .chars()
        .filter(|character| *character != '-')
        .map(|character| character.to_ascii_uppercase())
        .collect();
    let hyphens_where_a_uuid_has_them = sso_tenant_id
        .char_indices()
        .all(|(at, character)| matches!(at, 8 | 13 | 18 | 23) == (character == '-'));
    let shaped = sso_tenant_id.len() == TOKEN_DIGITS + 4
        && hyphens_where_a_uuid_has_them
        && digits.len() == TOKEN_DIGITS
        && digits
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte));

    if shaped {
        format!("{ENV_PREFIX}{digits}_")
    } else {
        String::new()
    }
}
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
    /// What a person typed: `env:NAME` names a variable, anything else is the secret itself. A variable
    /// has to begin with `prefix`, the tenant's own.
    pub fn parse(input: &str, prefix: &str) -> Result<Self, SecretRefusal> {
        let input = input.trim();
        match input.strip_prefix(ENV_MARK) {
            Some(name) if env_name_ok(name, prefix) => Ok(Self::Env(name.to_owned())),
            Some(_) => Err(SecretRefusal::EnvName),
            None if secret_ok(input) => Ok(Self::Sealed(input.to_owned())),
            None => Err(SecretRefusal::Weak),
        }
    }

    /// The secret to sign with, checked again each time: the name is judged, against the tenant's prefix,
    /// before anything is read, and the length too.
    pub fn resolve(&self, prefix: &str, variable: impl Fn(&str) -> Option<String>) -> Result<String, SecretRefusal> {
        let secret = match self {
            Self::Sealed(secret) => secret.clone(),
            Self::Env(name) if env_name_ok(name, prefix) => variable(name)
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

fn upper_digits_or_underscore(rest: &str) -> bool {
    !rest.is_empty()
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

/// Whether a variable may be read for the tenant whose prefix this is: it begins with it, and a name
/// of capitals, digits and underscores follows.
pub fn env_name_ok(name: &str, prefix: &str) -> bool {
    !prefix.is_empty()
        && name.len() <= ENV_NAME_MAX
        && name.strip_prefix(prefix).is_some_and(upper_digits_or_underscore)
}

/// Whether the process may be asked for a variable at all: one of the integrations, of whichever
/// tenant. Which tenant it is for is judged by `env_name_ok`, before this is asked.
pub fn env_family_ok(name: &str) -> bool {
    name.len() <= ENV_NAME_MAX && name.strip_prefix(ENV_PREFIX).is_some_and(upper_digits_or_underscore)
}
