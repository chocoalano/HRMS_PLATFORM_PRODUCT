//! Templates, letters and the provider's events in PostgreSQL. A letter is encrypted with the
//! application's key.

use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;

use super::records::{DocumentTemplate as TemplateRow, Letter, SignatureEvent, SignatureRequest as Row};
use crate::domains::employees::domain::repositories::SignatureRepository;
use crate::domains::employees::domain::{SignatureRequest, SignatureState, Template, TemplateDetails};
use crate::shared::tenancy::TenantScope;

pub struct PostgresSignatureRepository;

fn template(row: TemplateRow) -> Template {
    Template {
        id: row.id,
        details: TemplateDetails {
            name: row.name,
            kind: row.kind,
            body: row.body,
        },
    }
}

fn request(row: Row) -> SignatureRequest {
    SignatureRequest {
        id: row.id,
        employee_id: row.employee_id,
        title: row.title,
        kind: row.kind,
        letter: row.letter.map(|letter| letter.into_inner().body).unwrap_or_default(),
        state: SignatureState::parse(&row.state),
        provider: row.provider,
        provider_reference: row.provider_reference,
        requested_by_sub: row.requested_by_sub,
        hr_name: row.hr_name,
        hr_signed_at: row.hr_signed_at,
        viewed_at: row.viewed_at,
        signer_name: row.signer_name,
        signed_at: row.signed_at,
        declined_at: row.declined_at,
        decline_reason: row.decline_reason,
        document_id: row.document_id,
        created_at: row.created_at,
    }
}

impl SignatureRepository for PostgresSignatureRepository {
    async fn templates(&self, scope: TenantScope) -> laravel::Result<Vec<Template>> {
        let rows = TemplateRow::query()
            .filter(TemplateRow::tenant_id.eq(scope.id()))
            .order_by(TemplateRow::name.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(template).collect())
    }

    async fn template(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Template>> {
        let row = TemplateRow::query()
            .filter(TemplateRow::tenant_id.eq(scope.id()) & TemplateRow::id.eq(id))
            .first()
            .await?;

        Ok(row.map(template))
    }

    async fn add_template(&self, scope: TenantScope, details: &TemplateDetails) -> laravel::Result<u64> {
        let row = create!(TemplateRow {
            tenant_id: scope.id(),
            name: details.name.clone(),
            kind: details.kind,
            body: details.body.clone(),
        })
        .await?;

        Ok(row.id)
    }

    async fn save_template(&self, scope: TenantScope, id: u64, details: &TemplateDetails) -> laravel::Result<()> {
        update!(TemplateRow::query().filter(TemplateRow::tenant_id.eq(scope.id()) & TemplateRow::id.eq(id)) {
            name: details.name.clone(),
            kind: details.kind,
            body: details.body.clone(),
        })
        .await?;

        Ok(())
    }

    async fn remove_template(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        TemplateRow::query()
            .filter(TemplateRow::tenant_id.eq(scope.id()) & TemplateRow::id.eq(id))
            .delete()
            .await?;

        Ok(())
    }

    async fn add(&self, scope: TenantScope, request: &SignatureRequest) -> laravel::Result<u64> {
        let row = create!(Row {
            tenant_id: scope.id(),
            employee_id: request.employee_id,
            title: request.title.clone(),
            kind: request.kind,
            letter: (Letter {
                body: request.letter.clone()
            }),
            state: request.state.as_str().to_owned(),
            provider: request.provider.clone(),
            requested_by_sub: request.requested_by_sub.clone(),
        })
        .await?;

        Ok(row.id)
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<SignatureRequest>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(request))
    }

    async fn by_reference(&self, scope: TenantScope, reference: &str) -> laravel::Result<Option<SignatureRequest>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::provider_reference.eq(reference))
            .first()
            .await?;

        Ok(row.map(request))
    }

    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Vec<SignatureRequest>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(request).collect())
    }

    async fn unsettled(&self, scope: TenantScope) -> laravel::Result<Vec<SignatureRequest>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::state.ne("draft") & Row::state.ne("signed"))
            .order_by(Row::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(request).collect())
    }

    async fn sent(&self, scope: TenantScope, id: u64, reference: &str, hr_name: &str) -> laravel::Result<bool> {
        let changed = update!(Row::query().filter(
            Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::state.eq(SignatureState::Draft.as_str())
        ) {
            state: SignatureState::Sent.as_str().to_owned(),
            provider_reference: Some(reference.to_owned()),
            hr_name: Some(hr_name.to_owned()),
            hr_signed_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(changed > 0)
    }

    async fn move_on(
        &self,
        scope: TenantScope,
        request: &SignatureRequest,
        to: SignatureState,
        signer_name: Option<&str>,
        reason: Option<&str>,
    ) -> laravel::Result<bool> {
        let now: Timestamp = laravel::now().timestamp();
        let here = Row::tenant_id.eq(scope.id()) & Row::id.eq(request.id) & Row::state.eq(request.state.as_str());
        let at = |state: SignatureState, kept: Option<Timestamp>| (to == state).then_some(now).or(kept);
        let changed = update!(Row::query().filter(here) {
            state: to.as_str().to_owned(),
            viewed_at: request.viewed_at.or_else(|| at(SignatureState::Viewed, None)),
            signed_at: at(SignatureState::Signed, request.signed_at),
            signer_name: signer_name.map(str::to_owned).or_else(|| request.signer_name.clone()),
            declined_at: at(SignatureState::Declined, request.declined_at),
            decline_reason: reason.map(str::to_owned).or_else(|| request.decline_reason.clone()),
        })
        .await?;

        Ok(changed > 0)
    }

    async fn attach(&self, scope: TenantScope, id: u64, document_id: u64) -> laravel::Result<()> {
        update!(Row::query().filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id)) {
            document_id: Some(document_id),
        })
        .await?;

        Ok(())
    }

    async fn discard(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let removed = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::state.eq(SignatureState::Draft.as_str()))
            .delete()
            .await?;

        Ok(removed > 0)
    }

    async fn seen(&self, scope: TenantScope, provider: &str, event_id: &str) -> laravel::Result<bool> {
        SignatureEvent::query()
            .filter(
                SignatureEvent::tenant_id.eq(scope.id())
                    & SignatureEvent::provider.eq(provider)
                    & SignatureEvent::event_id.eq(event_id),
            )
            .exists()
            .await
    }

    async fn note_event(&self, scope: TenantScope, provider: &str, event_id: &str) -> laravel::Result<()> {
        let kept = create!(SignatureEvent {
            tenant_id: scope.id(),
            provider: provider.to_owned(),
            event_id: event_id.to_owned(),
        })
        .await;

        match kept {
            Err(error) if db::is_unique_violation(&error) => Ok(()),
            other => other.map(|_| ()),
        }
    }
}
