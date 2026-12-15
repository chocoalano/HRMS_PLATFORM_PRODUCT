//! The central database, and where every request starts.

use laravel::db;
use laravel::http::{Next, Request, Response, middleware};

/// The connection of the central database. Central models and the framework's tables name it, so
/// that they stay there inside a tenant's scope.
pub const CENTRAL: &str = "postgres";

/// Every request starts on the central database, whatever the code around it was doing: only
/// `tenancy::run` leads to a tenant's.
#[middleware]
pub async fn start_on_central(request: Request, next: Next) -> Response {
    db::using_connection(CENTRAL, Box::pin(next.run(request))).await
}
