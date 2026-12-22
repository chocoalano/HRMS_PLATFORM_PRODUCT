//! Meetings, private notes and action items in PostgreSQL. Everything written is encrypted.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    PerformanceActionItem as ItemRow, PerformanceMeeting as MeetingRow, PerformancePrivateNote as NoteRow,
};
use crate::domains::performance::domain::repositories::MeetingRepository;
use crate::domains::performance::domain::{
    ActionItem, ActionStatus, Meeting, MeetingContent, MeetingStatus, NewActionItem, NewMeeting,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresMeetingRepository;

/// An empty text is kept as none.
fn written(text: &str) -> Option<String> {
    Some(text.to_owned()).filter(|text| !text.is_empty())
}

impl MeetingRepository for PostgresMeetingRepository {
    async fn lock(&self, scope: TenantScope, subject: &str) -> laravel::Result<()> {
        let key = format!("performance_meeting:{}:{subject}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn of_person(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Meeting>> {
        let theirs = MeetingRow::manager_employee_id.eq(employee_id) | MeetingRow::report_employee_id.eq(employee_id);
        let rows = MeetingRow::query()
            .filter(MeetingRow::tenant_id.eq(scope.id()) & theirs)
            .order_by(MeetingRow::scheduled_on.desc())
            .order_by(MeetingRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Meeting::from).collect())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Meeting>> {
        let row = MeetingRow::query()
            .filter(MeetingRow::tenant_id.eq(scope.id()) & MeetingRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Meeting::from))
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<u64>> {
        let row = MeetingRow::query()
            .filter(
                MeetingRow::tenant_id.eq(scope.id())
                    & MeetingRow::created_by_sub.eq(created_by_sub.to_owned())
                    & MeetingRow::client_key.eq(client_key.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(|row| row.id))
    }

    async fn add(&self, scope: TenantScope, new: NewMeeting) -> laravel::Result<u64> {
        let content = new.content;
        let row = create!(MeetingRow {
            tenant_id: scope.id(),
            manager_employee_id: new.manager_employee_id,
            report_employee_id: new.report_employee_id,
            manager_sub: new.manager_sub,
            report_sub: new.report_sub,
            scheduled_on: content.scheduled_on,
            scheduled_time: content.scheduled_time,
            status: MeetingStatus::Planned,
            agenda: written(&content.agenda),
            shared_notes: written(&content.shared_notes),
            revision: 1,
            created_by_sub: new.created_by_sub,
            client_key: new.client_key,
        })
        .await?;

        Ok(row.id)
    }

    async fn update(
        &self,
        scope: TenantScope,
        id: u64,
        revision: u32,
        content: &MeetingContent,
    ) -> laravel::Result<bool> {
        let held = MeetingRow::tenant_id.eq(scope.id()) & MeetingRow::id.eq(id);
        let row = MeetingRow::query().filter(held).lock_for_update().first().await?;
        let Some(mut row) = row.filter(|row| u32::try_from(row.revision).is_ok_and(|now| now == revision)) else {
            return Ok(false);
        };
        let next = row.revision + 1;
        update!(row {
            scheduled_on: content.scheduled_on,
            scheduled_time: content.scheduled_time.clone(),
            agenda: written(&content.agenda),
            shared_notes: written(&content.shared_notes),
            revision: next,
        })
        .await?;

        Ok(true)
    }

    async fn set_status(&self, scope: TenantScope, id: u64, status: MeetingStatus) -> laravel::Result<()> {
        let held = MeetingRow::tenant_id.eq(scope.id()) & MeetingRow::id.eq(id);
        update!(MeetingRow::query().filter(held) { status: status }).await?;

        Ok(())
    }

    async fn private_note(
        &self,
        scope: TenantScope,
        meeting_id: u64,
        author_sub: &str,
    ) -> laravel::Result<Option<String>> {
        let row = NoteRow::query()
            .filter(
                NoteRow::tenant_id.eq(scope.id())
                    & NoteRow::meeting_id.eq(meeting_id)
                    & NoteRow::author_sub.eq(author_sub.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(|row| row.body.into_inner()))
    }

    async fn save_private_note(
        &self,
        scope: TenantScope,
        meeting_id: u64,
        author_sub: &str,
        body: &str,
    ) -> laravel::Result<()> {
        let held = NoteRow::tenant_id.eq(scope.id())
            & NoteRow::meeting_id.eq(meeting_id)
            & NoteRow::author_sub.eq(author_sub.to_owned());
        NoteRow::query().filter(held).delete().await?;
        if !body.is_empty() {
            create!(NoteRow {
                tenant_id: scope.id(),
                meeting_id: meeting_id,
                author_sub: author_sub.to_owned(),
                body: body.to_owned(),
            })
            .await?;
        }

        Ok(())
    }

    async fn action_items(&self, scope: TenantScope, meeting_ids: &[u64]) -> laravel::Result<Vec<ActionItem>> {
        if meeting_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = ItemRow::query()
            .filter(ItemRow::tenant_id.eq(scope.id()) & ItemRow::meeting_id.is_in(meeting_ids.to_vec()))
            .order_by(ItemRow::due_on.asc())
            .order_by(ItemRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(ActionItem::from).collect())
    }

    async fn action_item(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<ActionItem>> {
        let row = ItemRow::query()
            .filter(ItemRow::tenant_id.eq(scope.id()) & ItemRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(ActionItem::from))
    }

    async fn all_action_items(&self, scope: TenantScope, open_only: bool) -> laravel::Result<Vec<ActionItem>> {
        let mut query = ItemRow::query().filter(ItemRow::tenant_id.eq(scope.id()));
        if open_only {
            query = query.filter(ItemRow::status.eq(ActionStatus::Open));
        }
        let rows = query.order_by(ItemRow::id.asc()).get().await?;

        Ok(rows.into_iter().map(ActionItem::from).collect())
    }

    async fn action_by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<u64>> {
        let row = ItemRow::query()
            .filter(
                ItemRow::tenant_id.eq(scope.id())
                    & ItemRow::created_by_sub.eq(created_by_sub.to_owned())
                    & ItemRow::client_key.eq(client_key.to_owned()),
            )
            .first()
            .await?;

        Ok(row.map(|row| row.id))
    }

    async fn add_action_item(&self, scope: TenantScope, new: NewActionItem) -> laravel::Result<u64> {
        let row = create!(ItemRow {
            tenant_id: scope.id(),
            meeting_id: new.meeting_id,
            owner_employee_id: new.owner_employee_id,
            title: new.title,
            due_on: new.due_on,
            status: ActionStatus::Open,
            created_on: new.created_on,
            created_by_sub: new.created_by_sub,
            client_key: new.client_key,
        })
        .await?;

        Ok(row.id)
    }

    async fn update_action_item(
        &self,
        scope: TenantScope,
        id: u64,
        owner_employee_id: u64,
        title: &str,
        due_on: Date,
    ) -> laravel::Result<()> {
        let held = ItemRow::tenant_id.eq(scope.id()) & ItemRow::id.eq(id);
        update!(ItemRow::query().filter(held) {
            owner_employee_id: owner_employee_id,
            title: title.to_owned(),
            due_on: due_on,
        })
        .await?;

        Ok(())
    }

    async fn set_action_status(
        &self,
        scope: TenantScope,
        id: u64,
        status: ActionStatus,
        done_on: Option<Date>,
    ) -> laravel::Result<()> {
        let held = ItemRow::tenant_id.eq(scope.id()) & ItemRow::id.eq(id);
        update!(ItemRow::query().filter(held) {
            status: status,
            done_on: done_on,
        })
        .await?;

        Ok(())
    }
}
