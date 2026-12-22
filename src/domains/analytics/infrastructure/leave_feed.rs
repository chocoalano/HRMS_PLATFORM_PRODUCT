//! The rows of `leave`, through what its root offers and nothing else.

use crate::domains::analytics::domain::dataset::{Feed, FeedQuery, Row, Value};
use crate::domains::leave::{self, share_figures};
use crate::shared::tenancy::TenantScope;

pub async fn rows(scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
    let ports = leave::ports();
    let rows = match dataset {
        "leave.balances" => share_figures::balances(&ports, scope, query.period.to)
            .await?
            .into_iter()
            .map(balance_row)
            .collect(),
        "leave.requests" => share_figures::requests(&ports, scope, query.period.from, query.period.to)
            .await?
            .into_iter()
            .map(request_row)
            .collect(),
        other => return Err(laravel::Error::msg(format!("leave publishes no dataset `{other}`"))),
    };

    Ok(Feed {
        rows,
        as_of: laravel::now().timestamp(),
    })
}

fn balance_row(row: share_figures::BalanceRow) -> Row {
    Row::new([
        ("employee_id", id(row.employee_id)),
        ("number", Value::Text(row.number)),
        ("name", Value::Text(row.name)),
        ("department", row.department.map_or(Value::Null, Value::Text)),
        ("branch_id", row.branch_id.map_or(Value::Null, id)),
        ("branch", row.branch.map_or(Value::Null, Value::Text)),
        ("leave_type", Value::Text(row.leave_type)),
        ("balance_halves", Value::Int(row.balance_halves)),
        ("expired_halves", Value::Int(row.expired_halves)),
    ])
}

fn request_row(row: share_figures::RequestRow) -> Row {
    Row::new([
        ("employee_id", id(row.employee_id)),
        ("number", Value::Text(row.number)),
        ("name", Value::Text(row.name)),
        ("department", row.department.map_or(Value::Null, Value::Text)),
        ("branch_id", row.branch_id.map_or(Value::Null, id)),
        ("branch", row.branch.map_or(Value::Null, Value::Text)),
        ("leave_type", Value::Text(row.leave_type)),
        ("status", Value::Text(row.status.to_owned())),
        ("starts_on", Value::Date(row.starts_on)),
        ("ends_on", Value::Date(row.ends_on)),
        ("days_halves", Value::Int(row.days_halves)),
        ("paid", Value::Bool(row.paid)),
        ("requested_on", Value::Date(row.requested_on)),
    ])
}

fn id(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}
