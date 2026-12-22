//! The rows of `attendance`, through what its root offers and nothing else.

use crate::domains::analytics::domain::dataset::{Feed, FeedQuery, Row, Value};
use crate::domains::attendance::{self, share_figures};
use crate::shared::tenancy::TenantScope;

pub async fn rows(scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
    let rows = match dataset {
        "attendance.monthly" => share_figures::monthly(&attendance::ports(), scope, query.period.from, query.period.to)
            .await?
            .into_iter()
            .map(monthly_row)
            .collect(),
        other => {
            return Err(laravel::Error::msg(format!(
                "attendance publishes no dataset `{other}`"
            )));
        }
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
        ("scheduled_days", count(row.scheduled_days)),
        ("present_days", count(row.present_days)),
        ("late_days", count(row.late_days)),
        ("late_minutes", count(row.late_minutes)),
        ("absent_days", count(row.absent_days)),
        ("exceptions", count(row.exceptions)),
    ])
}

fn id(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}

fn count(number: u32) -> Value {
    Value::Int(i64::from(number))
}
