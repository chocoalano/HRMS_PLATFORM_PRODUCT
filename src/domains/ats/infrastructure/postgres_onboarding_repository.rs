//! Conversions, templates and tasks in PostgreSQL. A task's note is encrypted.

use laravel::db::{Condition, Json};
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::records::{
    AtsConversion as ConversionRow, AtsOnboardingTask as TaskRow, AtsOnboardingTemplate as TemplateRow,
    AtsOnboardingTemplateItem as ItemRow,
};
use crate::domains::ats::domain::repositories::OnboardingRepository;
use crate::domains::ats::domain::{
    Completion, Conversion, NewConversion, NewTask, Task, TaskNotice, TaskStatus, Template, TemplateItem,
};
use crate::shared::tenancy::TenantScope;

pub struct PostgresOnboardingRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

async fn held(scope: TenantScope, id: u64) -> laravel::Result<TaskRow> {
    TaskRow::query()
        .filter(TaskRow::tenant_id.eq(scope.id()) & TaskRow::id.eq(id))
        .first_or_fail()
        .await
}

/// The task while it is still to be done.
fn open(scope: TenantScope, id: u64) -> Condition {
    TaskRow::tenant_id.eq(scope.id()) & TaskRow::id.eq(id) & TaskRow::status.eq(TaskStatus::Open)
}

fn tasks(rows: Vec<TaskRow>) -> Vec<Task> {
    rows.into_iter().map(Task::from).collect()
}

async fn write_items(scope: TenantScope, template_id: u64, items: &[TemplateItem]) -> laravel::Result<()> {
    for (place, item) in (1u32..).zip(items) {
        create!(ItemRow {
            tenant_id: scope.id(),
            template_id: template_id,
            position: whole(place),
            title: item.title.clone(),
            task_group: item.group,
            kind: item.kind,
            due_days: item.due_days,
            owner_employee_id: item.owner_employee_id,
            requires_evidence: item.requires_evidence,
            depends_on: Json(item.depends_on.clone()),
        })
        .await?;
    }

    Ok(())
}

impl OnboardingRepository for PostgresOnboardingRepository {
    async fn add_conversion(&self, scope: TenantScope, new: NewConversion) -> laravel::Result<Conversion> {
        let row = create!(ConversionRow {
            tenant_id: scope.id(),
            application_id: new.application_id,
            candidate_id: new.candidate_id,
            requisition_id: new.requisition_id,
            employee_id: new.employee_id,
            mode: new.mode,
            start_date: new.start_date,
            converted_by_sub: new.converted_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn conversion(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Conversion>> {
        let row = ConversionRow::query()
            .filter(ConversionRow::tenant_id.eq(scope.id()) & ConversionRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Conversion::from))
    }

    async fn conversion_of(&self, scope: TenantScope, application_id: u64) -> laravel::Result<Option<Conversion>> {
        let row = ConversionRow::query()
            .filter(ConversionRow::tenant_id.eq(scope.id()) & ConversionRow::application_id.eq(application_id))
            .first()
            .await?;

        Ok(row.map(Conversion::from))
    }

    async fn conversions(&self, scope: TenantScope) -> laravel::Result<Vec<Conversion>> {
        let rows = ConversionRow::query()
            .filter(ConversionRow::tenant_id.eq(scope.id()))
            .order_by(ConversionRow::start_date.desc())
            .order_by(ConversionRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Conversion::from).collect())
    }

    async fn latest_conversion_of(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Option<Conversion>> {
        let row = ConversionRow::query()
            .filter(ConversionRow::tenant_id.eq(scope.id()) & ConversionRow::employee_id.eq(employee_id))
            .order_by(ConversionRow::id.desc())
            .first()
            .await?;

        Ok(row.map(Conversion::from))
    }

    async fn give_seat_back(&self, scope: TenantScope, conversion_id: u64, at: Timestamp) -> laravel::Result<bool> {
        let held = ConversionRow::tenant_id.eq(scope.id())
            & ConversionRow::id.eq(conversion_id)
            & ConversionRow::seat_returned_at.is_null();
        let written = update!(ConversionRow::query().filter(held) {
            seat_returned_at: Some(at),
        })
        .await?;

        Ok(written > 0)
    }

    async fn seats_given_back(&self, scope: TenantScope, requisition_id: u64) -> laravel::Result<Vec<u64>> {
        let rows = ConversionRow::query()
            .filter(
                ConversionRow::tenant_id.eq(scope.id())
                    & ConversionRow::requisition_id.eq(requisition_id)
                    & ConversionRow::seat_returned_at.is_not_null(),
            )
            .get()
            .await?;

        Ok(rows.into_iter().map(|row| row.application_id).collect())
    }

    async fn templates(&self, scope: TenantScope) -> laravel::Result<Vec<Template>> {
        let rows = TemplateRow::query()
            .filter(TemplateRow::tenant_id.eq(scope.id()))
            .order_by(TemplateRow::name.asc())
            .order_by(TemplateRow::id.asc())
            .get()
            .await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<u64> = rows.iter().map(|row| row.id).collect();
        let mut items = ItemRow::query()
            .filter(ItemRow::tenant_id.eq(scope.id()) & ItemRow::template_id.is_in(ids))
            .order_by(ItemRow::position.asc())
            .get()
            .await?
            .into_iter()
            .fold(std::collections::HashMap::new(), |mut by_template, row| {
                by_template
                    .entry(row.template_id)
                    .or_insert_with(Vec::new)
                    .push(TemplateItem::from(row));
                by_template
            });

        Ok(rows
            .into_iter()
            .map(|row| Template {
                id: Some(row.id),
                department_id: row.department_id,
                items: items.remove(&row.id).unwrap_or_default(),
                name: row.name,
            })
            .collect())
    }

    async fn save_template(&self, scope: TenantScope, template: &Template) -> laravel::Result<Option<u64>> {
        let id = match template.id {
            Some(id) => {
                let found = TemplateRow::query()
                    .filter(TemplateRow::tenant_id.eq(scope.id()) & TemplateRow::id.eq(id))
                    .first()
                    .await?;
                let Some(mut row) = found else {
                    return Ok(None);
                };
                update!(row {
                    department_id: template.department_id,
                    name: template.name.clone(),
                })
                .await?;
                ItemRow::query()
                    .filter(ItemRow::tenant_id.eq(scope.id()) & ItemRow::template_id.eq(id))
                    .delete()
                    .await?;

                id
            }
            None => {
                create!(TemplateRow {
                    tenant_id: scope.id(),
                    department_id: template.department_id,
                    name: template.name.clone(),
                })
                .await?
                .id
            }
        };
        write_items(scope, id, &template.items).await?;

        Ok(Some(id))
    }

    async fn remove_template(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        ItemRow::query()
            .filter(ItemRow::tenant_id.eq(scope.id()) & ItemRow::template_id.eq(id))
            .delete()
            .await?;
        let removed = TemplateRow::query()
            .filter(TemplateRow::tenant_id.eq(scope.id()) & TemplateRow::id.eq(id))
            .delete()
            .await?;

        Ok(removed > 0)
    }

    async fn add_tasks(&self, scope: TenantScope, new: Vec<NewTask>) -> laravel::Result<Vec<Task>> {
        let mut rows = Vec::with_capacity(new.len());
        for task in &new {
            rows.push(
                create!(TaskRow {
                    tenant_id: scope.id(),
                    conversion_id: task.conversion_id,
                    employee_id: task.employee_id,
                    position: whole(task.position),
                    title: task.title.clone(),
                    task_group: task.group,
                    kind: task.kind,
                    due_on: task.due_on,
                    owner_employee_id: task.owner_employee_id,
                    requires_evidence: task.requires_evidence,
                    depends_on: Json(Vec::new()),
                    status: TaskStatus::Open,
                    amount: task.amount,
                })
                .await?,
            );
        }
        // The ids are known only now.
        let ids: Vec<(u32, u64)> = new
            .iter()
            .zip(&rows)
            .map(|(task, row)| (task.position, row.id))
            .collect();
        for (task, row) in new.iter().zip(&mut rows) {
            let needed: Vec<u64> = task
                .depends_on
                .iter()
                .filter_map(|place| ids.iter().find(|(position, _)| position == place).map(|(_, id)| *id))
                .collect();
            if !needed.is_empty() {
                update!(row {
                    depends_on: Json(needed)
                })
                .await?;
            }
        }

        Ok(tasks(rows))
    }

    async fn task(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Task>> {
        let row = TaskRow::query()
            .filter(TaskRow::tenant_id.eq(scope.id()) & TaskRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Task::from))
    }

    async fn tasks_of(&self, scope: TenantScope, conversion_ids: &[u64]) -> laravel::Result<Vec<Task>> {
        if conversion_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = TaskRow::query()
            .filter(TaskRow::tenant_id.eq(scope.id()) & TaskRow::conversion_id.is_in(conversion_ids.to_vec()))
            .order_by(TaskRow::conversion_id.asc())
            .order_by(TaskRow::position.asc())
            .get()
            .await?;

        Ok(tasks(rows))
    }

    async fn tasks_for(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<Task>> {
        let theirs = TaskRow::owner_employee_id.eq(employee_id)
            | (TaskRow::employee_id.eq(employee_id)
                & TaskRow::task_group.eq(crate::domains::ats::domain::TaskGroup::Employee));
        let rows = TaskRow::query()
            .filter(TaskRow::tenant_id.eq(scope.id()))
            .filter(theirs)
            .order_by(TaskRow::due_on.asc())
            .order_by(TaskRow::id.asc())
            .get()
            .await?;

        Ok(tasks(rows))
    }

    async fn open_tasks(&self, scope: TenantScope) -> laravel::Result<Vec<Task>> {
        let rows = TaskRow::query()
            .filter(TaskRow::tenant_id.eq(scope.id()) & TaskRow::status.eq(TaskStatus::Open))
            .order_by(TaskRow::due_on.asc())
            .order_by(TaskRow::id.asc())
            .get()
            .await?;

        Ok(tasks(rows))
    }

    async fn assign(&self, scope: TenantScope, id: u64, owner_employee_id: Option<u64>) -> laravel::Result<bool> {
        let written = update!(TaskRow::query().filter(open(scope, id)) {
            owner_employee_id: owner_employee_id,
            reminded_on: None,
            escalated_on: None,
        })
        .await?;

        Ok(written > 0)
    }

    async fn complete(&self, scope: TenantScope, id: u64, completion: Completion) -> laravel::Result<bool> {
        let evidence = completion.evidence;
        // The database checks that it is still open as it writes: of two at once, one finds nothing.
        let written = update!(TaskRow::query().filter(open(scope, id)) {
            status: TaskStatus::Done,
            note: completion.note,
            evidence_path: evidence.as_ref().map(|file| file.path.clone()),
            evidence_name: evidence.as_ref().map(|file| file.name.clone()),
            evidence_mime: evidence.as_ref().map(|file| file.mime.clone()),
            evidence_sha256: evidence.as_ref().map(|file| file.sha256.clone()),
            done_by_sub: Some(completion.done_by_sub),
            done_at: Some(completion.done_at),
        })
        .await?;

        Ok(written > 0)
    }

    async fn noticed(&self, scope: TenantScope, id: u64, notice: TaskNotice, on: Date) -> laravel::Result<()> {
        let mut row = held(scope, id).await?;
        match notice {
            TaskNotice::Remind => update!(row { reminded_on: Some(on) }).await?,
            TaskNotice::Escalate => update!(row { escalated_on: Some(on) }).await?,
        }

        Ok(())
    }
}
