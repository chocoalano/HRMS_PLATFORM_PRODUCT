//! Offers in PostgreSQL. The letter and the reason an offer ended are encrypted.

use laravel::model::{create, update};
use laravel::time::civil::Date;

use super::records::AtsOffer as Row;
use crate::domains::ats::domain::repositories::OfferRepository;
use crate::domains::ats::domain::{NewOffer, Offer, OfferStamp, OfferStatus, OfferTerms};
use crate::shared::tenancy::TenantScope;

pub struct PostgresOfferRepository;

fn whole(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

async fn held(scope: TenantScope, id: u64) -> laravel::Result<Row> {
    Row::query()
        .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
        .first_or_fail()
        .await
}

impl OfferRepository for PostgresOfferRepository {
    async fn add(&self, scope: TenantScope, new: NewOffer) -> laravel::Result<Offer> {
        let row = create!(Row {
            tenant_id: scope.id(),
            application_id: new.application_id,
            version: whole(new.version),
            status: OfferStatus::Draft,
            job_title: new.terms.job_title,
            salary: new.terms.salary,
            start_date: new.terms.start_date,
            expires_on: new.terms.expires_on,
            template_id: new.terms.template_id,
            client_key: new.client_key,
            created_by_sub: new.created_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Offer>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Offer::from))
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<Offer>> {
        let theirs = Row::tenant_id.eq(scope.id())
            & Row::created_by_sub.eq(created_by_sub.to_owned())
            & Row::client_key.eq(client_key.to_owned());
        let row = Row::query().filter(theirs).first().await?;

        Ok(row.map(Offer::from))
    }

    async fn of_applications(&self, scope: TenantScope, application_ids: &[u64]) -> laravel::Result<Vec<Offer>> {
        if application_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::application_id.is_in(application_ids.to_vec()))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Offer::from).collect())
    }

    async fn by_reference(&self, scope: TenantScope, reference: &str) -> laravel::Result<Option<Offer>> {
        let theirs = Row::tenant_id.eq(scope.id()) & Row::provider_reference.eq(Some(reference.to_owned()));
        let row = Row::query().filter(theirs).first().await?;

        Ok(row.map(Offer::from))
    }

    async fn sent(&self, scope: TenantScope) -> laravel::Result<Vec<Offer>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::status.eq(OfferStatus::Sent))
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Offer::from).collect())
    }

    async fn save_terms(&self, scope: TenantScope, id: u64, terms: &OfferTerms) -> laravel::Result<()> {
        let mut row = held(scope, id).await?;
        update!(row {
            job_title: terms.job_title.clone(),
            salary: terms.salary,
            start_date: terms.start_date,
            expires_on: terms.expires_on,
            template_id: terms.template_id,
        })
        .await?;

        Ok(())
    }

    async fn transition(
        &self,
        scope: TenantScope,
        id: u64,
        from: OfferStatus,
        to: OfferStatus,
        stamp: OfferStamp,
    ) -> laravel::Result<bool> {
        let mut row = held(scope, id).await?;
        if row.status != from {
            return Ok(false);
        }
        match stamp {
            OfferStamp::None => update!(row { status: to }).await?,
            OfferStamp::Submitted { approval_request_id } => {
                update!(row {
                    status: to,
                    approval_request_id: Some(approval_request_id),
                })
                .await?
            }
            OfferStamp::Sent {
                letter,
                provider,
                reference,
                by_sub,
                at,
            } => {
                update!(row {
                    status: to,
                    letter: Some(letter),
                    provider: Some(provider),
                    provider_reference: Some(reference),
                    sent_by_sub: Some(by_sub),
                    sent_at: Some(at),
                })
                .await?
            }
            OfferStamp::Ended { at, reason } => {
                update!(row {
                    status: to,
                    responded_at: Some(at),
                    response_reason: reason,
                })
                .await?
            }
        };

        Ok(true)
    }

    async fn set_reminded(&self, scope: TenantScope, id: u64, on: Date) -> laravel::Result<()> {
        let mut row = held(scope, id).await?;
        update!(row { reminded_on: Some(on) }).await?;

        Ok(())
    }

    async fn reassign(&self, scope: TenantScope, id: u64, application_id: u64, version: u32) -> laravel::Result<()> {
        let mut row = held(scope, id).await?;
        let version = whole(version);
        update!(row {
            application_id: application_id,
            version: version,
        })
        .await?;

        Ok(())
    }
}
