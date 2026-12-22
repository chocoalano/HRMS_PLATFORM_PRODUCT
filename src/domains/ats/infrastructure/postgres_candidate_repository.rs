//! Candidates and their consents in PostgreSQL. Emails and phone numbers are encrypted with the
//! application's key; they are found again by a keyed hash of each, different in every tenant, so
//! that the database alone cannot be searched by trying every phone number.

use std::collections::HashMap;

use hmac::{Hmac, KeyInit, Mac};
use laravel::db::{self, Condition};
use laravel::model::{create, update};
use laravel::pagination::Paginator;
use laravel::time::civil::Date;
use sha2::Sha256;

use super::records::{AtsCandidate as Row, AtsConsent as ConsentRow};
use crate::domains::ats::domain::repositories::CandidateRepository;
use crate::domains::ats::domain::{
    Candidate, CandidateDetails, CandidateFilter, CandidateStatus, Consent, Cv, Identity, NewCandidate, NewConsent,
    Search,
};
use crate::shared::auth::User;
use crate::shared::tenancy::TenantScope;

pub struct PostgresCandidateRepository;

/// The application's key first, then the ones rotated out.
fn keys() -> Vec<String> {
    let config = laravel::config();

    config
        .app
        .key
        .iter()
        .chain(&config.app.previous_keys)
        .cloned()
        .collect()
}

fn hash(key: &str, scope: TenantScope, kind: &str, value: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(format!("ats-candidate-{kind}:{}:{value}", scope.id()).as_bytes());

    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The hash a record is written with.
fn current(scope: TenantScope, kind: &str, value: Option<&str>) -> Option<String> {
    value.map(|value| hash(&keys()[0], scope, kind, value))
}

/// Every hash a record with one of these values may have been written with.
fn any_key<'a>(scope: TenantScope, kind: &str, values: impl Iterator<Item = &'a str>) -> Vec<Option<String>> {
    let keys = keys();

    values
        .flat_map(|value| keys.iter().map(move |key| Some(hash(key, scope, kind, value))))
        .collect()
}

/// The tenant's records that still hold a person.
fn held(scope: TenantScope) -> Condition {
    Row::tenant_id.eq(scope.id()) & Row::merged_into_id.is_null() & Row::status.ne(CandidateStatus::Anonymized)
}

async fn write(scope: TenantScope, id: u64) -> laravel::Result<Row> {
    Row::query()
        .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
        .first_or_fail()
        .await
}

impl CandidateRepository for PostgresCandidateRepository {
    async fn lock(&self, scope: TenantScope) -> laravel::Result<()> {
        let key = format!("ats_candidates:{}", scope.id());
        db::query!("SELECT pg_advisory_xact_lock(hashtext({key}))")
            .statement()
            .await?;

        Ok(())
    }

    async fn add(&self, scope: TenantScope, new: NewCandidate) -> laravel::Result<Candidate> {
        let details = new.details;
        let row = create!(Row {
            tenant_id: scope.id(),
            full_name: details.full_name,
            email_hash: current(scope, "email", details.email.as_deref()),
            email: details.email,
            phone_hash: current(scope, "phone", details.phone.as_deref()),
            phone: details.phone,
            birth_date: details.birth_date,
            source: details.source,
            source_note: details.source_note,
            status: CandidateStatus::Active,
            talent_pool: false,
            client_key: new.client_key,
            created_by_sub: new.created_by_sub,
        })
        .await?;

        Ok(row.into())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Candidate>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Candidate::from))
    }

    async fn by_client_key(
        &self,
        scope: TenantScope,
        created_by_sub: &str,
        client_key: &str,
    ) -> laravel::Result<Option<Candidate>> {
        let row = Row::query()
            .filter(
                Row::tenant_id.eq(scope.id())
                    & Row::created_by_sub.eq(created_by_sub.to_owned())
                    & Row::client_key.eq(Some(client_key.to_owned())),
            )
            .first()
            .await?;

        Ok(row.map(Candidate::from))
    }

    async fn sharing(&self, scope: TenantScope, identities: &[Identity]) -> laravel::Result<Vec<Candidate>> {
        let emails = any_key(scope, "email", identities.iter().filter_map(|one| one.email.as_deref()));
        let phones = any_key(scope, "phone", identities.iter().filter_map(|one| one.phone.as_deref()));
        let births: Vec<_> = identities.iter().filter_map(|one| one.birth_date).map(Some).collect();
        if emails.is_empty() && phones.is_empty() && births.is_empty() {
            return Ok(Vec::new());
        }
        let shares = Row::email_hash.is_in(emails) | Row::phone_hash.is_in(phones) | Row::birth_date.is_in(births);
        let rows = Row::query()
            .filter(held(scope))
            .filter(shares)
            .order_by(Row::id.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Candidate::from).collect())
    }

    async fn search(
        &self,
        scope: TenantScope,
        filter: &CandidateFilter,
        search: Option<&Search>,
        per_page: u64,
        page: Option<u64>,
    ) -> laravel::Result<Paginator<Candidate>> {
        let mut query = Row::query().filter(held(scope));
        if let Some(source) = filter.source {
            query = query.filter(Row::source.eq(source));
        }
        if let Some(status) = filter.status {
            query = query.filter(Row::status.eq(status));
        }
        if let Some(on) = filter.talent_pool {
            query = query.filter(Row::talent_pool.eq(on));
        }
        if let Some(search) = search {
            let mut matching = Row::full_name.contains(&search.text);
            if let Some(email) = &search.email {
                matching |= Row::email_hash.is_in(any_key(scope, "email", std::iter::once(email.as_str())));
            }
            if let Some(phone) = &search.phone {
                matching |= Row::phone_hash.is_in(any_key(scope, "phone", std::iter::once(phone.as_str())));
            }
            query = query.filter(matching);
        }
        let found = query.order_by(Row::id.desc()).paginate(per_page).page(page).await?;

        Ok(found.map(Candidate::from))
    }

    async fn save_details(&self, scope: TenantScope, id: u64, details: &CandidateDetails) -> laravel::Result<()> {
        let mut row = write(scope, id).await?;
        update!(row {
            full_name: details.full_name.clone(),
            email_hash: current(scope, "email", details.email.as_deref()),
            email: details.email.clone(),
            phone_hash: current(scope, "phone", details.phone.as_deref()),
            phone: details.phone.clone(),
            birth_date: details.birth_date,
            source: details.source,
            source_note: details.source_note.clone(),
        })
        .await?;

        Ok(())
    }

    async fn set_cv(&self, scope: TenantScope, id: u64, cv: Option<&Cv>) -> laravel::Result<()> {
        let mut row = write(scope, id).await?;
        update!(row {
            cv_path: cv.map(|cv| cv.path.clone()),
            cv_name: cv.map(|cv| cv.name.clone()),
            cv_mime: cv.map(|cv| cv.mime.clone()),
            cv_sha256: cv.map(|cv| cv.sha256.clone()),
        })
        .await?;
        if cv.is_some() {
            update!(row { purged_on: None }).await?;
        }

        Ok(())
    }

    async fn set_shared_cv(&self, scope: TenantScope, id: u64, cv: Option<&Cv>) -> laravel::Result<()> {
        let mut row = write(scope, id).await?;
        update!(row {
            shared_cv_path: cv.map(|cv| cv.path.clone()),
            shared_cv_name: cv.map(|cv| cv.name.clone()),
            shared_cv_mime: cv.map(|cv| cv.mime.clone()),
            shared_cv_sha256: cv.map(|cv| cv.sha256.clone()),
        })
        .await?;
        if cv.is_some() {
            update!(row { purged_on: None }).await?;
        }

        Ok(())
    }

    async fn holding(&self, scope: TenantScope) -> laravel::Result<Vec<Candidate>> {
        let rows = Row::query().filter(held(scope)).order_by(Row::id.asc()).get().await?;

        Ok(rows.into_iter().map(Candidate::from).collect())
    }

    async fn strip(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let mut row = write(scope, id).await?;
        update!(row {
            email: None,
            email_hash: None,
            phone: None,
            phone_hash: None,
            birth_date: None,
            source_note: String::new(),
            talent_pool: false,
        })
        .await?;

        Ok(())
    }

    async fn set_talent_pool(&self, scope: TenantScope, id: u64, on: bool) -> laravel::Result<()> {
        let mut row = write(scope, id).await?;
        update!(row { talent_pool: on }).await?;

        Ok(())
    }

    async fn by_ids(&self, scope: TenantScope, ids: &[u64]) -> laravel::Result<Vec<Candidate>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.is_in(ids.to_vec()))
            .get()
            .await?;

        Ok(rows.into_iter().map(Candidate::from).collect())
    }

    async fn set_standing(
        &self,
        scope: TenantScope,
        id: u64,
        status: CandidateStatus,
        closed_on: Option<Date>,
    ) -> laravel::Result<()> {
        let mut row = write(scope, id).await?;
        update!(row {
            status: status,
            closed_on: closed_on,
        })
        .await?;

        Ok(())
    }

    async fn empty_into(&self, scope: TenantScope, id: u64, into: u64) -> laravel::Result<()> {
        let earlier = Row::tenant_id.eq(scope.id()) & Row::merged_into_id.eq(Some(id));
        update!(Row::query().filter(earlier) { merged_into_id: Some(into) }).await?;
        let mut row = write(scope, id).await?;
        update!(row {
            full_name: String::new(),
            email: None,
            email_hash: None,
            phone: None,
            phone_hash: None,
            birth_date: None,
            source_note: String::new(),
            cv_path: None,
            cv_name: None,
            cv_mime: None,
            cv_sha256: None,
            shared_cv_path: None,
            shared_cv_name: None,
            shared_cv_mime: None,
            shared_cv_sha256: None,
            status: CandidateStatus::Anonymized,
            talent_pool: false,
            client_key: None,
            merged_into_id: Some(into),
        })
        .await?;

        Ok(())
    }

    async fn add_consent(&self, scope: TenantScope, candidate_id: u64, new: NewConsent) -> laravel::Result<Consent> {
        let evidence = new.evidence;
        let row = create!(ConsentRow {
            tenant_id: scope.id(),
            candidate_id: candidate_id,
            text_version: new.text_version,
            method: new.method,
            obtained_on: new.term.obtained_on,
            expires_on: new.term.expires_on,
            evidence_path: evidence.as_ref().map(|one| one.path.clone()),
            evidence_mime: evidence.as_ref().map(|one| one.mime.clone()),
            evidence_sha256: evidence.map(|one| one.sha256),
            recorded_by_sub: new.recorded_by_sub,
        })
        .await?;
        let mut candidate = write(scope, candidate_id).await?;
        if candidate.purged_on.is_some() {
            update!(candidate { purged_on: None }).await?;
        }

        Ok(row.into())
    }

    async fn consents(&self, scope: TenantScope, candidate_ids: &[u64]) -> laravel::Result<Vec<Consent>> {
        if candidate_ids.is_empty() {
            return Ok(Vec::new());
        }
        let theirs = ConsentRow::tenant_id.eq(scope.id()) & ConsentRow::candidate_id.is_in(candidate_ids.to_vec());
        let rows = ConsentRow::query()
            .filter(theirs)
            .order_by(ConsentRow::id.desc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Consent::from).collect())
    }

    async fn move_consents(&self, scope: TenantScope, from: u64, to: u64) -> laravel::Result<()> {
        let theirs = ConsentRow::tenant_id.eq(scope.id()) & ConsentRow::candidate_id.eq(from);
        update!(ConsentRow::query().filter(theirs) { candidate_id: to }).await?;

        Ok(())
    }

    async fn account_names(&self, subs: &[String]) -> laravel::Result<HashMap<String, String>> {
        let users = User::query().filter(User::sub.is_in(subs.to_vec())).get().await?;

        Ok(users
            .into_iter()
            .map(|user| (user.sub.clone(), user.name.clone()))
            .collect())
    }
}
