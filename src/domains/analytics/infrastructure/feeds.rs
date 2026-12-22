//! The port `Feeds`, served by one adapter per domain that publishes datasets: the dataset's name says
//! which.

use crate::domains::analytics::application::ports::Feeds;
use crate::domains::analytics::domain::dataset::{Feed, FeedQuery};
use crate::domains::analytics::infrastructure::{
    ats_feed, attendance_feed, employees_feed, leave_feed, lms_feed, overtime_feed, payroll_feed, performance_feed,
};
use crate::shared::tenancy::TenantScope;

pub struct SourceFeeds;

impl Feeds for SourceFeeds {
    async fn rows(&self, scope: TenantScope, dataset: &str, query: &FeedQuery) -> laravel::Result<Feed> {
        match dataset.split_once('.').map(|(domain, _)| domain) {
            Some("employees") => employees_feed::rows(scope, dataset, query).await,
            Some("attendance") => attendance_feed::rows(scope, dataset, query).await,
            Some("leave") => leave_feed::rows(scope, dataset, query).await,
            Some("overtime") => overtime_feed::rows(scope, dataset, query).await,
            Some("payroll") => payroll_feed::rows(scope, dataset, query).await,
            Some("ats") => ats_feed::rows(scope, dataset, query).await,
            Some("performance") => performance_feed::rows(scope, dataset, query).await,
            Some("lms") => lms_feed::rows(scope, dataset, query).await,
            _ => Err(laravel::Error::msg(format!(
                "no domain publishes the dataset `{dataset}`"
            ))),
        }
    }
}
