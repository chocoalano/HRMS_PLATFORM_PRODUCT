//! A hired candidate becomes an employee: once, checked against who is on record already, within
//! the requisition's seats, and all of it or none.

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_pipeline::{covered, held, leave_the_rest, person};
use super::{manage_offers, manage_onboarding, manage_requisitions};
use crate::domains::ats::application::commands::{Becoming, Converting, Rights};
use crate::domains::ats::application::ports::{Journal, Ports, Staff, Vault, Wages};
use crate::domains::ats::domain::repositories::{
    CandidateRepository, OnboardingRepository, PipelineRepository, RequisitionRepository,
};
use crate::domains::ats::domain::{
    Application, ApplicationStatus, AuditAction, AuditEntry, CANDIDATE_CONVERTED, Candidate, CandidateStatus,
    Conversion, ConversionMode, ConversionRefusal, EmployeeContact, NewConversion, Offer, Requisition, SameAs,
    same_person, seat_free, starts_later, takes_hires,
};
use crate::domains::employees::{Conflict, Employee, EmployeeDetails, EmployeeStatus, Starting};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Someone on record who may be the candidate.
pub struct Matched {
    pub employee: Employee,
    pub how: SameAs,
}

/// What the conversion page starts from.
pub struct Preview {
    pub application: Application,
    pub requisition: Requisition,
    pub candidate: Candidate,
    /// The offer they accepted.
    pub offer: Option<Offer>,
    pub matches: Vec<Matched>,
    /// What already stands in the way, whatever HR types.
    pub blocked: Option<ConversionRefusal>,
    pub conversion: Option<Conversion>,
}

/// The records that share an email, a phone number or a NIK with any of these.
async fn matching(
    ports: &impl Ports,
    scope: TenantScope,
    contacts: &[(Option<&str>, Option<&str>)],
    nik: Option<&str>,
) -> laravel::Result<Vec<Matched>> {
    let everyone = ports.staff().everyone(scope).await?;
    let holders = match nik {
        Some(nik) => ports.staff().nik_holders(scope, nik).await?,
        None => Vec::new(),
    };
    let others: Vec<EmployeeContact> = everyone
        .iter()
        .map(|one| EmployeeContact {
            id: one.id,
            email: one.email.clone(),
            phone: one.phone.clone(),
        })
        .collect();
    let mut found: Vec<(u64, SameAs)> = Vec::new();
    for (email, phone) in contacts {
        found.extend(same_person(*email, *phone, &holders, &others));
    }
    found.sort();
    found.dedup_by_key(|one| one.0);

    Ok(everyone
        .into_iter()
        .filter_map(|employee| {
            let how = found.iter().find(|one| one.0 == employee.id)?.1;

            Some(Matched { employee, how })
        })
        .collect())
}

/// A number as it is kept is its country code and digits, without the plus that says so.
fn kept_phone(candidate: &Candidate) -> Option<String> {
    candidate.details.phone.as_ref().map(|digits| format!("+{digits}"))
}

/// What stands in the way of converting this application, apart from what HR types. `Ok` carries
/// the offer they accepted.
async fn checked(
    ports: &impl Ports,
    scope: TenantScope,
    application: &Application,
    requisition: &Requisition,
    candidate: &Candidate,
) -> laravel::Result<Result<Option<Offer>, ConversionRefusal>> {
    if application.status != ApplicationStatus::Hired {
        return Ok(Err(ConversionRefusal::NotPicked));
    }
    if candidate.status == CandidateStatus::Hired {
        return Ok(Err(ConversionRefusal::Hired));
    }
    if !covered(ports, scope, candidate.id, tenancy::today()).await? {
        return Ok(Err(ConversionRefusal::NoConsent));
    }
    if !takes_hires(requisition.status) {
        return Ok(Err(ConversionRefusal::Cancelled));
    }
    let mut accepted = manage_offers::accepted(ports, scope, requisition.id).await?;
    let own = accepted
        .iter()
        .position(|one| one.application_id == application.id)
        .map(|at| accepted.remove(at));
    let elsewhere = u32::try_from(accepted.len()).unwrap_or(u32::MAX);
    // Someone who accepted keeps their seat whether or not anyone else has said yes since.
    let held_elsewhere = if own.is_some() { 0 } else { elsewhere };
    if !seat_free(requisition.details.headcount, requisition.hired_count, held_elsewhere) {
        return Ok(Err(ConversionRefusal::NoSeat));
    }

    Ok(Ok(own))
}

/// The conversion page of an application. `None` when there is no such application.
pub async fn preview(ports: &impl Ports, scope: TenantScope, application_id: u64) -> laravel::Result<Option<Preview>> {
    let Some(application) = ports.pipeline().application(scope, application_id).await? else {
        return Ok(None);
    };
    let Some(requisition) = ports.requisitions().find(scope, application.requisition_id).await? else {
        return Ok(None);
    };
    let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
        return Ok(None);
    };
    let conversion = ports.onboarding().conversion_of(scope, application.id).await?;
    let (offer, blocked, matches) = if conversion.is_some() {
        (None, None, Vec::new())
    } else {
        let phone = kept_phone(&candidate);
        let contact = (candidate.details.email.as_deref(), phone.as_deref());
        let matches = matching(ports, scope, &[contact], None).await?;
        match checked(ports, scope, &application, &requisition, &candidate).await? {
            Ok(offer) => (offer, None, matches),
            Err(refusal) => (None, Some(refusal), matches),
        }
    };

    Ok(Some(Preview {
        application,
        requisition,
        candidate,
        offer,
        matches,
        blocked,
        conversion,
    }))
}

fn refusal_of(conflict: Conflict) -> laravel::Result<ConversionRefusal> {
    match conflict {
        Conflict::Number => Ok(ConversionRefusal::NumberTaken),
        Conflict::Email => Ok(ConversionRefusal::EmailTaken),
        Conflict::Nik => Ok(ConversionRefusal::NikTaken),
        other => Err(laravel::Error::msg(format!(
            "the employee record was refused: {other:?}"
        ))),
    }
}

/// What was made, for the steps that follow.
struct Made {
    employee: Employee,
    mode: ConversionMode,
    /// The names of the fields the record took from the form.
    fields: Vec<&'static str>,
    /// An existing record of someone who had left, which HR has to set to work again.
    returning: bool,
}

/// Converts the application. Sent twice, it answers with what the first made. A refusal leaves
/// nothing behind.
pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    application_id: u64,
    command: &Converting,
    rights: Rights,
) -> laravel::Result<Result<Conversion, ConversionRefusal>> {
    let scope = TenantScope::of(tenant);
    if command.salary.is_some_and(|pay| pay <= 0) {
        return Ok(Err(ConversionRefusal::BadSalary));
    }
    // A refusal found after something was written has to undo it, so it leaves as an error.
    let mut late = None;
    let mut cv_moved = None;
    let done = db::transaction(async |_| {
        let Some((application, requisition)) = held(ports, scope, application_id).await? else {
            return Ok(Err(ConversionRefusal::Unknown));
        };
        if let Some(done) = ports.onboarding().conversion_of(scope, application.id).await? {
            return Ok(Ok(done));
        }
        let Some(candidate) = person(ports, scope, application.candidate_id).await? else {
            return Ok(Err(ConversionRefusal::Unknown));
        };
        let offer = match checked(ports, scope, &application, &requisition, &candidate).await? {
            Ok(offer) => offer,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if offer.is_none() && !command.confirm_no_offer {
            return Ok(Err(ConversionRefusal::NoOffer));
        }
        let made = match make(ports, tenant, user, &candidate, &requisition, command, rights).await? {
            Ok(made) => made,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let employee = &made.employee;

        // From here on the record is written.
        if manage_requisitions::register_hire(ports, tenant, user, requisition.id)
            .await?
            .is_err()
        {
            late = Some(ConversionRefusal::NoSeat);
            return Err(laravel::Error::msg("no seat left"));
        }
        let conversion = ports
            .onboarding()
            .add_conversion(
                scope,
                NewConversion {
                    application_id: application.id,
                    candidate_id: candidate.id,
                    requisition_id: requisition.id,
                    employee_id: employee.id,
                    mode: made.mode,
                    start_date: command.start_date,
                    converted_by_sub: user.sub.clone(),
                },
            )
            .await?;
        if let Becoming::Created { nik: Some(nik), .. } = &command.becoming
            && rights.sensitive
            && let Err(conflict) = ports.staff().keep_nik(tenant, user, employee, nik).await?
        {
            late = Some(refusal_of(conflict)?);
            return Err(laravel::Error::msg("the identity numbers were refused"));
        }
        let unrecorded = match command.salary {
            Some(pay) => {
                let kept = command.record_salary
                    && rights.payroll
                    && ports
                        .wages()
                        .record(tenant, user, employee.id, command.start_date, pay)
                        .await?;
                (!kept).then_some(pay)
            }
            None => None,
        };
        // A CV that is not moved stays on the record until the time it is kept is over.
        if let Some(cv) = &candidate.cv
            && command.keep_cv
            && rights.sensitive
        {
            let contents = ports.vault().get(&cv.path).await?;
            ports
                .staff()
                .keep_cv(tenant, user, employee, cv.name.clone(), cv.mime.clone(), contents)
                .await?;
            ports.candidates().set_cv(scope, candidate.id, None).await?;
            cv_moved = Some(cv.path.clone());
        }
        ports.candidates().strip(scope, candidate.id).await?;
        ports
            .candidates()
            .set_standing(scope, candidate.id, CandidateStatus::Hired, Some(tenancy::today()))
            .await?;
        leave_the_rest(ports, tenant, user, candidate.id, application.id).await?;
        manage_offers::end_unanswered(ports, tenant, user, application.id).await?;

        let start = manage_onboarding::Start {
            conversion: &conversion,
            employee,
            requisition: &requisition,
            unrecorded_pay: unrecorded,
            returning: made.returning,
        };
        manage_onboarding::start(ports, tenant, user, start).await?;

        let subject = format!("application:{}", application.id);
        let meta = json!({
            "application_id": application.id,
            "candidate_id": candidate.id,
            "requisition_id": requisition.id,
            "employee_id": employee.id,
            "mode": made.mode.as_str(),
            "start_date": command.start_date.to_string(),
        });
        let mut audited = meta.clone();
        audited["fields"] = json!(made.fields);
        let entry = AuditEntry {
            action: AuditAction::CandidateConverted,
            subject: subject.clone(),
            meta: audited,
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), CANDIDATE_CONVERTED, &subject, meta)
            .await?;

        Ok(Ok(conversion))
    })
    .await;

    match done {
        Ok(Ok(conversion)) => {
            // The record no longer points at it; a failure here leaves a file nobody can reach.
            if let Some(path) = cv_moved
                && let Err(error) = ports.vault().remove(&path).await
            {
                tracing::warn!("a converted candidate's CV was not removed: {error}");
            }

            Ok(Ok(conversion))
        }
        Ok(Err(refusal)) => Ok(Err(refusal)),
        Err(error) => late.map_or(Err(error), |refusal| Ok(Err(refusal))),
    }
}

/// Makes the record, or finds the one to link to. It refuses before it writes anything.
async fn make(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    candidate: &Candidate,
    requisition: &Requisition,
    command: &Converting,
    rights: Rights,
) -> laravel::Result<Result<Made, ConversionRefusal>> {
    let scope = TenantScope::of(tenant);
    let phone = kept_phone(candidate);
    let contact = (candidate.details.email.as_deref(), phone.as_deref());

    match &command.becoming {
        Becoming::Linked { employee_id } => {
            // Only someone the records say may be this person, so a slip cannot tie them to anyone.
            let Some(matched) = matching(ports, scope, &[contact], None)
                .await?
                .into_iter()
                .find(|one| one.employee.id == *employee_id)
            else {
                return Ok(Err(ConversionRefusal::NoEmployee));
            };

            Ok(Ok(Made {
                returning: matched.employee.status.has_left(),
                employee: matched.employee,
                mode: ConversionMode::Linked,
                fields: Vec::new(),
            }))
        }
        Becoming::Created {
            details,
            employment_type,
            contract_end,
            nik,
            confirm_former,
        } => {
            let typed = (details.email.as_deref(), details.phone.as_deref());
            // Looked up only for whoever may see them: a refusal would say the number is on record.
            let known_nik = nik.as_deref().filter(|_| rights.sensitive);
            let matches = matching(ports, scope, &[contact, typed], known_nik).await?;
            if matches.iter().any(|one| !one.employee.status.has_left()) {
                return Ok(Err(ConversionRefusal::Duplicate));
            }
            if !matches.is_empty() && !confirm_former {
                return Ok(Err(ConversionRefusal::Former));
            }
            let details = prepared(details, command.start_date);
            let fields = filled(&details);
            let starting = Starting {
                reason: Some(format!("Diterima lewat lowongan {}", requisition.number)),
                effective_date: Some(command.start_date),
                employment: Some((*employment_type, *contract_end)),
            };

            Ok(match ports.staff().create(tenant, user, details, starting).await? {
                Ok(employee) => Ok(Made {
                    employee,
                    mode: ConversionMode::Created,
                    fields,
                    returning: false,
                }),
                Err(conflict) => Err(refusal_of(conflict)?),
            })
        }
    }
}

/// Someone whose first day is ahead waits for it; one who has started is working.
fn prepared(details: &EmployeeDetails, start: Date) -> EmployeeDetails {
    let mut details = details.clone();
    details.hire_date = Some(start);
    details.status = if starts_later(start, tenancy::today()) {
        EmployeeStatus::Incoming
    } else {
        EmployeeStatus::Active
    };

    details
}

fn filled(details: &EmployeeDetails) -> Vec<&'static str> {
    [
        ("employee_number", true),
        ("full_name", true),
        ("email", details.email.is_some()),
        ("phone", details.phone.is_some()),
        ("birth_date", details.birth_date.is_some()),
        ("gender", details.gender.is_some()),
        ("department", details.department.is_some()),
        ("position", details.position.is_some()),
        ("hire_date", true),
        ("address", details.address.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, there)| there.then_some(name))
    .collect()
}
