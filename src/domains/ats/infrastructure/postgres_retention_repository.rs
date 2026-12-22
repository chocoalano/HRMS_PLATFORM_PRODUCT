//! Retention settings and requests in PostgreSQL, and the removing of what is kept of a candidate.

use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::{
    AtsApplication as ApplicationRow, AtsCandidate as CandidateRow, AtsConsent as ConsentRow,
    AtsDataRequest as RequestRow, AtsInterview as InterviewRow, AtsInterviewer as PanelRow, AtsOffer as OfferRow,
    AtsRetentionSettings as SettingsRow, AtsScorecard as CardRow, AtsStageChange as ChangeRow,
};
use crate::domains::ats::domain::repositories::RetentionRepository;
use crate::domains::ats::domain::{CandidateStatus, DataRequest, NewDataRequest, RetentionSettings};
use crate::shared::tenancy::TenantScope;

pub struct PostgresRetentionRepository;

async fn settings_row(scope: TenantScope) -> laravel::Result<Option<SettingsRow>> {
    SettingsRow::query()
        .filter(SettingsRow::tenant_id.eq(scope.id()))
        .first()
        .await
}

/// The applications of these records, and the interviews of those.
async fn hung_on(scope: TenantScope, candidate_ids: Vec<u64>) -> laravel::Result<(Vec<u64>, Vec<u64>)> {
    let theirs = ApplicationRow::tenant_id.eq(scope.id()) & ApplicationRow::candidate_id.is_in(candidate_ids);
    let applications: Vec<u64> = ApplicationRow::query()
        .filter(theirs)
        .get()
        .await?
        .into_iter()
        .map(|row| row.id)
        .collect();
    if applications.is_empty() {
        return Ok((applications, Vec::new()));
    }
    let theirs = InterviewRow::tenant_id.eq(scope.id()) & InterviewRow::application_id.is_in(applications.clone());
    let interviews = InterviewRow::query()
        .filter(theirs)
        .get()
        .await?
        .into_iter()
        .map(|row| row.id)
        .collect();

    Ok((applications, interviews))
}

impl RetentionRepository for PostgresRetentionRepository {
    async fn settings(&self, scope: TenantScope) -> laravel::Result<Option<RetentionSettings>> {
        Ok(settings_row(scope).await?.map(|row| RetentionSettings {
            months: u32::try_from(row.months).unwrap_or(1),
            mode: row.mode,
        }))
    }

    async fn save_settings(
        &self,
        scope: TenantScope,
        settings: RetentionSettings,
        by_sub: &str,
    ) -> laravel::Result<()> {
        let months = i32::try_from(settings.months).unwrap_or(1);
        match settings_row(scope).await? {
            Some(mut row) => {
                update!(row {
                    months: months,
                    mode: settings.mode,
                    updated_by_sub: by_sub.to_owned(),
                })
                .await?;
            }
            None => {
                create!(SettingsRow {
                    tenant_id: scope.id(),
                    months: months,
                    mode: settings.mode,
                    updated_by_sub: by_sub,
                })
                .await?;
            }
        }

        Ok(())
    }

    async fn add_request(&self, scope: TenantScope, new: NewDataRequest) -> laravel::Result<DataRequest> {
        let row = create!(RequestRow {
            tenant_id: scope.id(),
            candidate_id: new.candidate_id,
            kind: new.kind,
            method: new.method,
            received_on: new.received_on,
            recorded_by_sub: new.recorded_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn requests_of(&self, scope: TenantScope, candidate_id: u64) -> laravel::Result<Vec<DataRequest>> {
        let theirs = RequestRow::tenant_id.eq(scope.id()) & RequestRow::candidate_id.eq(candidate_id);
        let rows = RequestRow::query()
            .filter(theirs)
            .order_by(RequestRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(DataRequest::from).collect())
    }

    async fn waiting_requests(&self, scope: TenantScope) -> laravel::Result<Vec<DataRequest>> {
        let waiting = RequestRow::tenant_id.eq(scope.id())
            & RequestRow::cancelled_at.is_null()
            & RequestRow::fulfilled_at.is_null();
        let rows = RequestRow::query()
            .filter(waiting)
            .order_by(RequestRow::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(DataRequest::from).collect())
    }

    async fn cancel_request(&self, scope: TenantScope, id: u64, restore: bool) -> laravel::Result<()> {
        let one = RequestRow::tenant_id.eq(scope.id()) & RequestRow::id.eq(id);
        update!(RequestRow::query().filter(one) {
            cancelled_at: Some(laravel::now().timestamp()),
        })
        .await?;
        if restore {
            let taken = ConsentRow::tenant_id.eq(scope.id()) & ConsentRow::withdrawn_by_request_id.eq(Some(id));
            update!(ConsentRow::query().filter(taken) { withdrawn_by_request_id: None }).await?;
        }

        Ok(())
    }

    async fn fulfil_requests(&self, scope: TenantScope, candidate_id: u64) -> laravel::Result<()> {
        let waiting = RequestRow::tenant_id.eq(scope.id())
            & RequestRow::candidate_id.eq(candidate_id)
            & RequestRow::cancelled_at.is_null()
            & RequestRow::fulfilled_at.is_null();
        update!(RequestRow::query().filter(waiting) {
            fulfilled_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn move_requests(&self, scope: TenantScope, from: u64, to: u64) -> laravel::Result<()> {
        let theirs = RequestRow::tenant_id.eq(scope.id()) & RequestRow::candidate_id.eq(from);
        update!(RequestRow::query().filter(theirs) { candidate_id: to }).await?;

        Ok(())
    }

    async fn withdraw_consents(&self, scope: TenantScope, candidate_id: u64, request_id: u64) -> laravel::Result<()> {
        let theirs = ConsentRow::tenant_id.eq(scope.id())
            & ConsentRow::candidate_id.eq(candidate_id)
            & ConsentRow::withdrawn_by_request_id.is_null();
        update!(ConsentRow::query().filter(theirs) {
            withdrawn_by_request_id: Some(request_id),
        })
        .await?;

        Ok(())
    }

    async fn forget_text(&self, scope: TenantScope, application_ids: &[u64]) -> laravel::Result<()> {
        if application_ids.is_empty() {
            return Ok(());
        }
        let ids = application_ids.to_vec();
        let history = ChangeRow::tenant_id.eq(scope.id()) & ChangeRow::application_id.is_in(ids.clone());
        update!(ChangeRow::query().filter(history) { reason: None }).await?;
        let interviews = InterviewRow::tenant_id.eq(scope.id()) & InterviewRow::application_id.is_in(ids.clone());
        update!(InterviewRow::query().filter(interviews) {
            place: String::new(),
            note: String::new(),
        })
        .await?;
        let cards = CardRow::tenant_id.eq(scope.id()) & CardRow::application_id.is_in(ids.clone());
        update!(CardRow::query().filter(cards) { note: None }).await?;
        let offers = OfferRow::tenant_id.eq(scope.id()) & OfferRow::application_id.is_in(ids);
        update!(OfferRow::query().filter(offers) {
            letter: None,
            response_reason: None,
        })
        .await?;

        Ok(())
    }

    async fn forget_files(&self, scope: TenantScope, candidate_id: u64, on: Date) -> laravel::Result<()> {
        let one = CandidateRow::tenant_id.eq(scope.id()) & CandidateRow::id.eq(candidate_id);
        update!(CandidateRow::query().filter(one) {
            cv_path: None,
            cv_name: None,
            cv_mime: None,
            cv_sha256: None,
            shared_cv_path: None,
            shared_cv_name: None,
            shared_cv_mime: None,
            shared_cv_sha256: None,
            purged_on: Some(on),
        })
        .await?;
        let theirs = ConsentRow::tenant_id.eq(scope.id()) & ConsentRow::candidate_id.eq(candidate_id);
        update!(ConsentRow::query().filter(theirs) {
            evidence_path: None,
            evidence_mime: None,
            evidence_sha256: None,
        })
        .await?;

        Ok(())
    }

    async fn anonymize(&self, scope: TenantScope, candidate_id: u64) -> laravel::Result<()> {
        let one = CandidateRow::tenant_id.eq(scope.id()) & CandidateRow::id.eq(candidate_id);
        update!(CandidateRow::query().filter(one) {
            full_name: String::new(),
            email: None,
            email_hash: None,
            phone: None,
            phone_hash: None,
            birth_date: None,
            source_note: String::new(),
            client_key: None,
            talent_pool: false,
            status: CandidateStatus::Anonymized,
        })
        .await?;

        Ok(())
    }

    async fn delete(&self, scope: TenantScope, candidate_id: u64) -> laravel::Result<()> {
        let folded = CandidateRow::tenant_id.eq(scope.id()) & CandidateRow::merged_into_id.eq(Some(candidate_id));
        let mut records: Vec<u64> = CandidateRow::query()
            .filter(folded)
            .get()
            .await?
            .into_iter()
            .map(|row| row.id)
            .collect();
        records.push(candidate_id);
        let (applications, interviews) = hung_on(scope, records.clone()).await?;
        if !interviews.is_empty() {
            let panels = PanelRow::tenant_id.eq(scope.id()) & PanelRow::interview_id.is_in(interviews);
            PanelRow::query().filter(panels).delete().await?;
        }
        if !applications.is_empty() {
            let ids = applications.clone();
            CardRow::query()
                .filter(CardRow::tenant_id.eq(scope.id()) & CardRow::application_id.is_in(ids.clone()))
                .delete()
                .await?;
            InterviewRow::query()
                .filter(InterviewRow::tenant_id.eq(scope.id()) & InterviewRow::application_id.is_in(ids.clone()))
                .delete()
                .await?;
            OfferRow::query()
                .filter(OfferRow::tenant_id.eq(scope.id()) & OfferRow::application_id.is_in(ids.clone()))
                .delete()
                .await?;
            ChangeRow::query()
                .filter(ChangeRow::tenant_id.eq(scope.id()) & ChangeRow::application_id.is_in(ids.clone()))
                .delete()
                .await?;
            ApplicationRow::query()
                .filter(ApplicationRow::tenant_id.eq(scope.id()) & ApplicationRow::id.is_in(ids))
                .delete()
                .await?;
        }
        ConsentRow::query()
            .filter(ConsentRow::tenant_id.eq(scope.id()) & ConsentRow::candidate_id.is_in(records.clone()))
            .delete()
            .await?;
        CandidateRow::query()
            .filter(CandidateRow::tenant_id.eq(scope.id()) & CandidateRow::id.is_in(records))
            .delete()
            .await?;

        Ok(())
    }
}
