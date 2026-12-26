//! Reading a dataset on behalf of a person: through their audience, past the dataset's floor, narrowed
//! by their filters, and no further than the dataset allows.

use std::sync::Arc;

use crate::domains::analytics::application::ports::{Feeds, Ports, Scoped};
use crate::domains::analytics::application::services::derive_audience;
use crate::domains::analytics::domain::dataset::{DatasetSpec, FeedQuery, Row};
use crate::domains::analytics::domain::{AnalyticsRefusal, Audience, Lineage};
use crate::shared::auth::User;
use crate::shared::tenancy::branch_access::{self, Seen};
use crate::shared::tenancy::{Tenant, TenantScope};

/// Rows of one dataset, and where they came from.
#[derive(Clone, Debug)]
pub struct Dataset {
    pub audience: Audience,
    pub rows: Vec<Row>,
    pub lineage: Lineage,
}

pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    spec: &DatasetSpec,
    query: &FeedQuery,
) -> laravel::Result<Result<Dataset, AnalyticsRefusal>> {
    let scoped = match derive_audience::run(ports, tenant, user).await? {
        Ok(scoped) => scoped,
        Err(refusal) => return Ok(Err(refusal)),
    };

    read(ports, TenantScope::of(tenant), scoped, spec, query).await
}

/// The same for someone whose audience is already worked out, and no further than the dataset allows.
pub async fn read(
    ports: &impl Ports,
    scope: TenantScope,
    scoped: Scoped,
    spec: &DatasetSpec,
    query: &FeedQuery,
) -> laravel::Result<Result<Dataset, AnalyticsRefusal>> {
    Ok(match read_unbounded(ports, scope, scoped, spec, query).await? {
        Ok(dataset) if dataset.rows.len() > spec.max_rows => Err(AnalyticsRefusal::TooManyRows),
        other => other,
    })
}

/// The same, with the number of rows left to the caller. A feed is read whole before it is narrowed,
/// so what a caller can still do is refuse as soon as its own last narrowing is done, before it builds
/// anything out of the rows: it is not a cap on what the feed reads into memory.
pub async fn read_unbounded(
    ports: &impl Ports,
    scope: TenantScope,
    scoped: Scoped,
    spec: &DatasetSpec,
    query: &FeedQuery,
) -> laravel::Result<Result<Dataset, AnalyticsRefusal>> {
    if let Err(refusal) = spec.open_to(scoped.audience) {
        return Ok(Err(refusal));
    }
    // A total of the whole company cannot be cut down to some of the people: it would not be what it says.
    if spec.floor == Audience::Company && branch_access::limit().is_some() {
        return Ok(Err(AnalyticsRefusal::BeyondScope));
    }
    for filter in &query.filters {
        if let Err(refusal) = filter.check(spec) {
            return Ok(Err(refusal));
        }
    }

    let feed = branch_access::within(narrowed(scoped.people), ports.feeds().rows(scope, spec.key, query)).await?;
    if let Some(wrong) = feed.rows.iter().find_map(|row| spec.mismatch(row)) {
        return Err(laravel::Error::msg(format!(
            "a feed of {} broke its contract: {wrong}",
            spec.key
        )));
    }
    let rows: Vec<Row> = feed
        .rows
        .into_iter()
        .filter(|row| query.filters.iter().all(|filter| filter.passes(row)))
        .collect();

    Ok(Ok(Dataset {
        audience: scoped.audience,
        lineage: Lineage {
            dataset: spec.key,
            as_of: feed.as_of,
            rows: rows.len(),
            metric_versions: Vec::new(),
            snapshot: None,
        },
        rows,
    }))
}

/// What the audience reaches, and no more than the request this runs in reaches: a job or an API call
/// that was limited to some branches stays limited whatever the reader would otherwise see.
pub fn narrowed(audience: Seen) -> Seen {
    match (audience, branch_access::limit()) {
        (seen, None) => seen,
        (None, Some(limit)) => Some(Arc::new(limit.into_iter().collect())),
        (Some(seen), Some(limit)) => Some(Arc::new(limit.into_iter().filter(|id| seen.contains(id)).collect())),
    }
}
