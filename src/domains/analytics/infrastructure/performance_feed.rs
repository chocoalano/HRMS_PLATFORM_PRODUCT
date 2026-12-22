//! The rows of `performance`, through what its root offers and nothing else.

use crate::domains::analytics::domain::dataset::{Feed, FeedQuery, Row, Value};
use crate::domains::performance::{self, share_figures};
use crate::shared::tenancy::TenantScope;

pub async fn rows(scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
    let ports = performance::ports();
    let (from, to) = (query.period.from, query.period.to);
    let rows = match dataset {
        "performance.goal_progress" => share_figures::goals(&ports, scope, from, to)
            .await?
            .into_iter()
            .map(|one| {
                cycle_row(
                    &one.who,
                    &one.of,
                    [
                        ("plan_status", Value::Text(one.plan_status.to_owned())),
                        ("goals", Value::Int(i64::from(one.goals))),
                        ("achieved", Value::Int(i64::from(one.achieved))),
                    ],
                )
            })
            .collect(),
        "performance.review_progress" => share_figures::reviews(&ports, scope, from, to)
            .await?
            .into_iter()
            .map(|one| {
                cycle_row(
                    &one.who,
                    &one.of,
                    [
                        ("assigned", Value::Int(i64::from(one.assigned))),
                        ("sent", Value::Int(i64::from(one.sent))),
                    ],
                )
            })
            .collect(),
        "performance.results" => share_figures::results(&ports, scope, from, to)
            .await?
            .into_iter()
            .map(|one| {
                cycle_row(
                    &one.who,
                    &one.of,
                    [
                        ("score_hundredths", Value::Int(one.score_hundredths)),
                        (
                            "box_number",
                            one.box_number.map_or(Value::Null, |one| Value::Int(i64::from(one))),
                        ),
                        ("version", Value::Int(i64::from(one.version))),
                    ],
                )
            })
            .collect(),
        other => {
            return Err(laravel::Error::msg(format!(
                "performance publishes no dataset `{other}`"
            )));
        }
    };

    Ok(Feed {
        rows,
        as_of: laravel::now().timestamp(),
    })
}

fn cycle_row<const N: usize>(
    who: &share_figures::Who,
    of: &share_figures::Of,
    more: [(&'static str, Value); N],
) -> Row {
    Row::new([
        ("employee_id", id(who.employee_id)),
        ("number", Value::Text(who.number.clone())),
        ("name", Value::Text(who.name.clone())),
        ("department", who.department.clone().map_or(Value::Null, Value::Text)),
        ("branch_id", who.branch_id.map_or(Value::Null, id)),
        ("branch", who.branch.clone().map_or(Value::Null, Value::Text)),
        ("cycle_id", id(of.cycle_id)),
        ("cycle", Value::Text(of.cycle.clone())),
        ("starts_on", Value::Date(of.starts_on)),
        ("ends_on", Value::Date(of.ends_on)),
    ])
    .with_all(more)
}

fn id(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}
