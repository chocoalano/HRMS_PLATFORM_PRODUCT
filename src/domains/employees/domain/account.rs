/// A person's account at the platform, as far as employees are concerned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: u64,
    pub sub: String,
    pub name: String,
    pub email: String,
}

/// Someone the platform lets into a tenant, with the roles they hold there and the permissions
/// granted to them directly.
#[derive(Clone, Debug)]
pub struct Member {
    pub account: Account,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}
