//! The rows of `employees`, through what its root offers and nothing else.

use laravel::time::civil::Date;

use crate::domains::analytics::domain::dataset::{Feed, FeedQuery, Row, Value};
use crate::domains::employees::{self, MovementRow, RosterRow, share_figures};
use crate::shared::tenancy::TenantScope;

pub async fn rows(scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
    let ports = employees::ports();
    let rows = match dataset {
        "employees.roster" => share_figures::roster(&ports, scope, query.period.to)
            .await?
            .into_iter()
            .map(roster_row)
            .collect(),
        "employees.movements" => share_figures::movements(&ports, scope, query.period.from, query.period.to)
            .await?
            .into_iter()
            .map(movement_row)
            .collect(),
        other => return Err(laravel::Error::msg(format!("employees publishes no dataset `{other}`"))),
    };

    Ok(Feed {
        rows,
        as_of: laravel::now().timestamp(),
    })
}

fn roster_row(row: RosterRow) -> Row {
    Row::new([
        ("employee_id", id(row.employee_id)),
        ("number", Value::Text(row.number)),
        ("name", Value::Text(row.name)),
        ("department", text(row.department)),
        ("position", text(row.position)),
        ("branch_id", row.branch_id.map_or(Value::Null, id)),
        ("branch", text(row.branch)),
        ("status", Value::Text(row.status.to_owned())),
        ("employment_type", text(row.employment_type)),
        ("joined_on", date(row.joined_on)),
        ("left_on", date(row.left_on)),
        ("gender", text(row.gender)),
        ("age", row.age.map_or(Value::Null, |years| Value::Int(i64::from(years)))),
        (
            "tenure_months",
            row.tenure_months
                .map_or(Value::Null, |months| Value::Int(i64::from(months))),
        ),
    ])
}

fn movement_row(row: MovementRow) -> Row {
    Row::new([
        ("employee_id", id(row.employee_id)),
        ("number", Value::Text(row.number)),
        ("name", Value::Text(row.name)),
        ("movement", Value::Text(row.movement.to_owned())),
        ("effective_date", Value::Date(row.effective_date)),
        ("employment_type", Value::Text(row.employment_type.to_owned())),
        ("department", text(row.department)),
        ("position", text(row.position)),
        ("branch_id", row.branch_id.map_or(Value::Null, id)),
        ("branch", text(row.branch)),
    ])
}

fn id(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}

fn text(value: Option<String>) -> Value {
    value.map_or(Value::Null, Value::Text)
}

fn date(value: Option<Date>) -> Value {
    value.map_or(Value::Null, Value::Date)
}
