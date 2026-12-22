//! The rows of `payroll`, through what its root offers and nothing else: the figures of the periods
//! that were locked, as they were locked.

use crate::domains::analytics::domain::dataset::{Feed, FeedQuery, Row, Value};
use crate::domains::payroll::{self, share_figures};
use crate::shared::tenancy::TenantScope;

pub async fn rows(scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
    let ports = payroll::ports();
    let rows = match dataset {
        "payroll.period_figures" => share_figures::periods(&ports, scope, query.period.to)
            .await?
            .into_iter()
            .map(period_row)
            .collect(),
        "payroll.person_figures" => share_figures::people(&ports, scope, query.period.from, query.period.to)
            .await?
            .into_iter()
            .map(person_row)
            .collect(),
        other => return Err(laravel::Error::msg(format!("payroll publishes no dataset `{other}`"))),
    };

    Ok(Feed {
        rows,
        as_of: laravel::now().timestamp(),
    })
}

fn period_row(row: share_figures::PeriodRow) -> Row {
    Row::new([
        ("period", Value::Text(row.period)),
        ("starts_on", Value::Date(row.starts_on)),
        ("ends_on", Value::Date(row.ends_on)),
        ("state", Value::Text(row.state.to_owned())),
        ("version", Value::Int(i64::from(row.version))),
        ("snapshot_id", id(row.snapshot_id)),
        ("rule_version", Value::Text(row.rule_version)),
        ("employees", Value::Int(i64::from(row.employees))),
        ("gross", Value::Money(row.gross)),
        ("net", Value::Money(row.net)),
        ("overtime", Value::Money(row.overtime)),
    ])
}

fn person_row(row: share_figures::PersonRow) -> Row {
    Row::new([
        ("employee_id", id(row.employee_id)),
        ("number", Value::Text(row.number)),
        ("name", Value::Text(row.name)),
        ("department", row.department.map_or(Value::Null, Value::Text)),
        ("branch_id", row.branch_id.map_or(Value::Null, id)),
        ("branch", row.branch.map_or(Value::Null, Value::Text)),
        ("period", Value::Text(row.period)),
        ("ends_on", Value::Date(row.ends_on)),
        ("version", Value::Int(i64::from(row.version))),
        ("snapshot_id", id(row.snapshot_id)),
        ("gross", Value::Money(row.gross)),
        ("net", Value::Money(row.net)),
        ("overtime", Value::Money(row.overtime)),
    ])
}

fn id(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}
