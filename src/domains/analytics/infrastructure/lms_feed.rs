//! The rows of `lms`, through what its root offers and nothing else.

use crate::domains::analytics::domain::dataset::{Feed, FeedQuery, Row, Value};
use crate::domains::lms::{self, share_figures};
use crate::shared::tenancy::TenantScope;

pub async fn rows(scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
    let rows = match dataset {
        "lms.enrollments" => share_figures::enrollments(&lms::ports(), scope, query.period.from, query.period.to)
            .await?
            .into_iter()
            .map(enrollment_row)
            .collect(),
        other => return Err(laravel::Error::msg(format!("lms publishes no dataset `{other}`"))),
    };

    Ok(Feed {
        rows,
        as_of: laravel::now().timestamp(),
    })
}

fn enrollment_row(row: share_figures::EnrollmentRow) -> Row {
    Row::new([
        ("employee_id", id(row.employee_id)),
        ("number", Value::Text(row.number)),
        ("name", Value::Text(row.name)),
        ("department", row.department.map_or(Value::Null, Value::Text)),
        ("branch_id", row.branch_id.map_or(Value::Null, id)),
        ("branch", row.branch.map_or(Value::Null, Value::Text)),
        ("course_id", id(row.course_id)),
        ("course", Value::Text(row.course)),
        ("assigned_on", Value::Date(row.assigned_on)),
        ("due_on", row.due_on.map_or(Value::Null, Value::Date)),
        ("completed_on", row.completed_on.map_or(Value::Null, Value::Date)),
        ("status", Value::Text(row.status.to_owned())),
        ("left", Value::Bool(row.left)),
        ("seconds", Value::Int(i64::try_from(row.seconds).unwrap_or(i64::MAX))),
        ("score", row.score.map_or(Value::Null, |one| Value::Int(i64::from(one)))),
        ("attempts", Value::Int(i64::from(row.attempts))),
    ])
}

fn id(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}
