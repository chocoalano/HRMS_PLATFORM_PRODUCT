//! Announcements and who opened them, in PostgreSQL.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::{Announcement as Row, AnnouncementRead as ReadRow, AnnouncementVote as VoteRow};
use crate::domains::organization::domain::repositories::AnnouncementRepository;
use crate::domains::organization::domain::{Announcement, Attached, Audience, NewAnnouncement, Poll, Receipt, Vote};
use crate::shared::tenancy::TenantScope;

pub struct PostgresAnnouncementRepository;

/// The two columns an audience is kept in, besides its kind.
fn target(audience: &Audience) -> (Option<u64>, Option<String>) {
    match audience {
        Audience::Company => (None, None),
        Audience::Branch { id } => (Some(*id), None),
        Audience::Department { name } => (None, Some(name.clone())),
    }
}

/// The question and the options' list, as they are kept.
fn asked(poll: Option<&Poll>) -> laravel::Result<(Option<String>, Option<String>)> {
    Ok(match poll {
        Some(poll) => (Some(poll.question.clone()), Some(serde_json::to_string(&poll.options)?)),
        None => (None, None),
    })
}

fn file(attachment: Option<&Attached>) -> (Option<String>, Option<String>) {
    match attachment {
        Some(attached) => (Some(attached.path.clone()), Some(attached.name.clone())),
        None => (None, None),
    }
}

fn one(scope: TenantScope, id: u64) -> laravel::db::Condition {
    Row::tenant_id.eq(scope.id()) & Row::id.eq(id)
}

impl AnnouncementRepository for PostgresAnnouncementRepository {
    async fn all(&self, scope: TenantScope) -> laravel::Result<Vec<Announcement>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Announcement::from).collect())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Announcement>> {
        let row = Row::query().filter(one(scope, id)).first().await?;

        Ok(row.map(Announcement::from))
    }

    async fn add(
        &self,
        scope: TenantScope,
        content: &NewAnnouncement,
        attachment: Option<&Attached>,
        publish_at: Option<Timestamp>,
        by: &str,
    ) -> laravel::Result<Announcement> {
        let (branch_id, department) = target(&content.audience);
        let (poll_question, poll_options) = asked(content.poll.as_ref())?;
        let (attachment_path, attachment_name) = file(attachment);
        let row = create!(Row {
            tenant_id: scope.id(),
            title: content.title.clone(),
            body: content.body.clone(),
            audience: content.audience.kind(),
            branch_id: branch_id,
            department: department,
            version: 1,
            poll_question: poll_question,
            poll_options: poll_options,
            attachment_path: attachment_path,
            attachment_name: attachment_name,
            publish_at: publish_at,
            created_by_sub: by,
        })
        .await?;

        Ok(row.into())
    }

    async fn change(
        &self,
        scope: TenantScope,
        id: u64,
        content: &NewAnnouncement,
        attachment: Option<&Attached>,
        publish_at: Option<Timestamp>,
        version: u32,
    ) -> laravel::Result<()> {
        let (branch_id, department) = target(&content.audience);
        let (poll_question, poll_options) = asked(content.poll.as_ref())?;
        let (attachment_path, attachment_name) = file(attachment);
        update!(Row::query().filter(one(scope, id)) {
            title: content.title.clone(),
            body: content.body.clone(),
            audience: content.audience.kind().to_owned(),
            branch_id: branch_id,
            department: department,
            version: i32::try_from(version).unwrap_or(i32::MAX),
            poll_question: poll_question,
            poll_options: poll_options,
            attachment_path: attachment_path,
            attachment_name: attachment_name,
            publish_at: publish_at,
        })
        .await?;

        Ok(())
    }

    async fn publish(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        update!(Row::query().filter(one(scope, id)) {
            published_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn rename_department(&self, scope: TenantScope, from: &str, to: &str) -> laravel::Result<()> {
        let name = from.to_lowercase();
        let named = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .filter(db::raw!("lower(department) = {name}"));
        update!(named {
            department: Some(to.to_owned()),
        })
        .await?;

        Ok(())
    }

    async fn withdraw(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        update!(Row::query().filter(one(scope, id)) {
            withdrawn_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn receipts(&self, scope: TenantScope) -> laravel::Result<Vec<Receipt>> {
        let rows = ReadRow::query()
            .filter(ReadRow::tenant_id.eq(scope.id()))
            .order_by(ReadRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Receipt::from).collect())
    }

    async fn record_read(&self, scope: TenantScope, id: u64, employee_id: u64, version: u32) -> laravel::Result<()> {
        let version = i32::try_from(version).unwrap_or(i32::MAX);
        ReadRow::first_or_create(
            ReadRow::tenant_id.eq(scope.id())
                & ReadRow::announcement_id.eq(id)
                & ReadRow::employee_id.eq(employee_id)
                & ReadRow::version.eq(version),
            create!(ReadRow {
                tenant_id: scope.id(),
                announcement_id: id,
                employee_id: employee_id,
                version: version,
                read_at: laravel::now().timestamp(),
            }),
        )
        .await?;

        Ok(())
    }

    async fn votes(&self, scope: TenantScope) -> laravel::Result<Vec<Vote>> {
        let rows = VoteRow::query()
            .filter(VoteRow::tenant_id.eq(scope.id()))
            .order_by(VoteRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Vote::from).collect())
    }

    async fn record_vote(&self, scope: TenantScope, id: u64, employee_id: u64, choice: usize) -> laravel::Result<()> {
        let choice = i32::try_from(choice).unwrap_or(i32::MAX);
        let theirs =
            VoteRow::tenant_id.eq(scope.id()) & VoteRow::announcement_id.eq(id) & VoteRow::employee_id.eq(employee_id);
        match VoteRow::query().filter(theirs).first().await? {
            Some(kept) => {
                update!(VoteRow::query().filter(VoteRow::id.eq(kept.id)) {
                    choice: choice,
                })
                .await?;
            }
            None => {
                create!(VoteRow {
                    tenant_id: scope.id(),
                    announcement_id: id,
                    employee_id: employee_id,
                    choice: choice,
                })
                .await?;
            }
        }

        Ok(())
    }
}
