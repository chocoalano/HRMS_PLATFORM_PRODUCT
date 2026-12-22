//! The rows of `ats`, through what its root offers and nothing else. No row says who applied.

use crate::domains::analytics::domain::dataset::{Feed, FeedQuery, Row, Value};
use crate::domains::ats::{self, share_figures};
use crate::shared::tenancy::TenantScope;

pub async fn rows(scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
    let ports = ats::ports();
    let (from, to) = (query.period.from, query.period.to);
    let rows = match dataset {
        "ats.requisitions" => share_figures::requisitions(&ports, scope, from, to)
            .await?
            .into_iter()
            .map(requisition_row)
            .collect(),
        "ats.pipeline" => share_figures::pipeline(&ports, scope, from, to)
            .await?
            .into_iter()
            .map(pipeline_row)
            .collect(),
        other => return Err(laravel::Error::msg(format!("ats publishes no dataset `{other}`"))),
    };

    Ok(Feed {
        rows,
        as_of: laravel::now().timestamp(),
    })
}

fn requisition_row(row: share_figures::RequisitionRow) -> Row {
    Row::new([
        ("requisition_id", id(row.requisition_id)),
        ("number", Value::Text(row.number)),
        ("title", Value::Text(row.title)),
        ("department", row.department.map_or(Value::Null, Value::Text)),
        ("status", Value::Text(row.status.to_owned())),
        ("headcount", Value::Int(i64::from(row.headcount))),
        ("hired", Value::Int(i64::from(row.hired))),
        ("opened_on", Value::Date(row.opened_on)),
        ("closed_on", row.closed_on.map_or(Value::Null, Value::Date)),
        ("target_on", Value::Date(row.target_on)),
    ])
}

fn pipeline_row(row: share_figures::PipelineRow) -> Row {
    Row::new([
        ("application_id", id(row.application_id)),
        ("requisition_id", id(row.requisition_id)),
        ("requisition_number", Value::Text(row.requisition_number)),
        ("department", row.department.map_or(Value::Null, Value::Text)),
        ("status", Value::Text(row.status.to_owned())),
        ("applied_on", Value::Date(row.applied_on)),
        ("hired_on", row.hired_on.map_or(Value::Null, Value::Date)),
        ("opened_on", row.opened_on.map_or(Value::Null, Value::Date)),
        ("stage", row.stage.map_or(Value::Null, Value::Text)),
        (
            "stage_position",
            row.stage_position.map_or(Value::Null, |one| Value::Int(i64::from(one))),
        ),
        ("ended_here", Value::Bool(row.ended_here)),
        (
            "offer_status",
            row.offer_status.map_or(Value::Null, |one| Value::Text(one.to_owned())),
        ),
        ("offer_sent_on", row.offer_sent_on.map_or(Value::Null, Value::Date)),
    ])
}

fn id(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}
