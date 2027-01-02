//! Who is signed in and what they may do.

pub mod access;
pub mod bearer;
pub mod client;
pub mod handlers;
pub mod inertia;
pub mod support;
mod user;

pub use user::User;

#[cfg(test)]
mod tests {
    mod access_tests;
    mod bearer_tests;
    mod sign_in_tests;
    mod stored_names_tests;
    mod support_token_tests;
}
