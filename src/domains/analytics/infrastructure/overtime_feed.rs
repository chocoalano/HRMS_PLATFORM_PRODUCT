//! The rows of `overtime`, through what its root offers and nothing else.

use crate::domains::analytics::domain::dataset::{Feed, FeedQuery, Row, Value};
use crate::domains::overtime::{self, share_figures};
use crate::shared::tenancy::TenantScope;

pub async fn rows(scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
    let rows = match dataset {
        "overtime.monthly" => share_figures::monthly(&overtime::ports(), scope, query.period.from, query.period.to)
            .await?
            .into_iter()
            .map(monthly_row)
            .collect(),
        other => return Err(laravel::Error::msg(format!("overtime publishes no dataset `{other}`"))),
    };

    Ok(Feed {
        rows,
        as_of: laravel::now().timestamp(),
    })
}

fn monthly_row(row: share_figures::MonthlyRow) -> Row {
    Row::new([
        ("employee_id", id(row.employee_id)),
        ("number", Value::Text(row.number)),
        ("name", Value::Text(row.name)),
        ("department", row.department.map_or(Value::Null, Value::Text)),
        ("branch_id", row.branch_id.map_or(Value::Null, id)),
        ("branch", row.branch.map_or(Value::Null, Value::Text)),
        ("month", Value::Date(row.month)),
        ("requests", Value::Int(i64::from(row.requests))),
        ("minutes", Value::Int(i64::from(row.minutes))),
        ("weighted_units", Value::Int(i64::from(row.weighted_units))),
    ])
}

fn id(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}
