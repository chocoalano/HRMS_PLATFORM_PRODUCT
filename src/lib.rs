mod app;
pub mod domains;
pub mod routes;
pub mod shared;
#[cfg(test)]
mod testing;

pub use app::{configure, create};
