//! A hired candidate becoming an employee, over HTTP: once, without duplicates, within the seats,
//! and with nothing left behind when it cannot be finished.

use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::offer_flow_tests::{Offering, act, answered, made, offering, send};
use super::pipeline_flow_tests::{
    Office, added, move_card, moved, office, opened, page, published, registered, scheduled, siti, trail,
};
use crate::domains::ats::records::Offer;
use crate::domains::ats::records::{Application as ApplicationRow, Candidate, Conversion, OnboardingTask, Requisition};
use crate::domains::ats::{ApplicationStatus, OfferStatus, RequisitionStatus};
use crate::domains::employees::records::{Employee, EmployeeDocument, EmploymentChange};
use crate::domains::employees::{EmployeeStatus, EmploymentType, Movement};
use crate::domains::organization::Approval;
use crate::domains::payroll::{PayrollRepository as _, Ports as _};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{self, TenantScope};
use crate::testing::fixtures::workforce::{Person, employee, tenant};
use crate::testing::fixtures::{api, bearers, break_writes_to, create, in_tenant, platform, tenant_id};

/// Sari, who keeps recruitment and employee records, and may set pay.
pub(super) async fn converter(app: &Application, platform: &FakePlatform) -> Person {
    Person::with(
        app,
        platform,
        "sub-sari",
        &[
            permission::ATS_MANAGE,
            permission::ATS_RECRUIT,
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_CREATE,
            permission::EMPLOYEES_SENSITIVE,
            permission::EMPLOYEES_INVITE,
            permission::PAYROLL_MANAGE,
            permission::SELF_VIEW,
        ],
    )
    .await
}

/// Siti offered Rp 6.000.000 from 4 January 2027, having said yes, and on the hired stage.
pub(super) async fn hired(app: &Application, office: &Office, headcount: u32) -> Offering {
    let set = offering(app, office, headcount).await;
    let offer = made(app, &office.recruiter, set.application, set.template, 6_000_000, "o-1").await;
    send(app, &office.recruiter, offer)
        .await
        .assert_redirect_back_without_errors();
    answered(app, &office.recruiter, offer, "accepted", "")
        .await
        .assert_redirect_back_without_errors();
    move_card(app, &office.recruiter, set.requisition, set.candidate, "Hired", "")
        .await
        .await
        .assert_redirect_back_without_errors();

    set
}

/// What HR sends for a new record.
pub(super) fn record(number: &str) -> Value {
    json!({
        "mode": "create",
        "employee_number": number,
        "full_name": "Siti Aminah",
        "email": "siti@contoh.com",
        "phone": "",
        "position": "Kasir Senior",
        "hire_date": "2027-01-04",
        "employment_type": "permanent",
        "salary": 6_000_000,
        "record_salary": true,
    })
}

pub(super) fn convert(app: &Application, who: &Person, application: u64, body: &Value) -> TestRequest {
    who.post(
        app,
        &format!("/ats/applications/{application}/conversion"),
        body.clone(),
    )
}

/// Converts and returns the conversion's id, from where the page sends HR next.
pub(super) async fn converted(app: &Application, who: &Person, application: u64, body: &Value) -> u64 {
    let answer = convert(app, who, application, body).await;
    answer.assert_status(303);

    answer
        .header("location")
        .and_then(|to| to.strip_prefix("/ats/onboarding/"))
        .unwrap_or_else(|| panic!("converted: {:?}", answer.header("location")))
        .parse()
        .unwrap()
}

/// What the page says of the refusal.
pub(super) async fn refused(app: &Application, who: &Person, field: &str) -> String {
    let answer = who.get(app, "/ats/candidates").await;
    let errors = answer.assert_inertia().prop("errors").cloned().unwrap_or_default();

    errors[field]
        .as_str()
        .unwrap_or_else(|| panic!("no error on {field}: {errors}"))
        .to_owned()
}

pub(super) async fn employees() -> Vec<Employee> {
    in_tenant("maju-jaya", async || {
        Employee::query().order_by(Employee::id.asc()).get().await.unwrap()
    })
    .await
}

async fn hired_count(requisition: u64) -> i32 {
    in_tenant("maju-jaya", async || {
        Requisition::find(requisition).await.unwrap().unwrap().hired_count
    })
    .await
}

/// Nothing of a conversion is there.
async fn untouched(requisition: u64, employees_before: usize) {
    assert_eq!(employees().await.len(), employees_before);
    assert_eq!(hired_count(requisition).await, 0);
    in_tenant("maju-jaya", async || {
        assert!(Conversion::query().get().await.unwrap().is_empty());
        assert!(OnboardingTask::query().get().await.unwrap().is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_accepted_candidate_becomes_a_waiting_employee_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let hr = converter(&app, &platform).await;
    let form = format!("/ats/applications/{}/conversion", set.application);

    let suggestion = page(&app, &hr, &form, "suggestion").await;
    assert_eq!(suggestion["salary"], 6_000_000);
    assert_eq!(suggestion["hire_date"], "2027-01-04");
    assert_eq!(suggestion["position"], "Kasir Senior");
    assert_eq!(suggestion["email"], "siti@contoh.com");
    assert_eq!(page(&app, &hr, &form, "matches").await, json!([]));
    assert_eq!(page(&app, &hr, &form, "blocked").await, Value::Null);

    let before = employees().await.len();
    let conversion = converted(&app, &hr, set.application, &record("E-100")).await;
    // Sent twice, the form is answered with what it made the first time.
    assert_eq!(
        converted(&app, &hr, set.application, &record("E-101")).await,
        conversion
    );

    let all = employees().await;
    assert_eq!(all.len(), before + 1);
    let new = all.last().unwrap();
    assert_eq!(new.employee_number, "E-100");
    assert_eq!(new.status, EmployeeStatus::Incoming);
    assert_eq!(new.hire_date, Some("2027-01-04".parse().unwrap()));
    assert_eq!(new.position.as_deref(), Some("Kasir Senior"));
    assert_eq!(hired_count(set.requisition).await, 1);

    let new_id = new.id;
    let maju = tenant().await;
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&maju);
        let salaries = crate::domains::payroll::ports()
            .payroll()
            .salaries(scope)
            .await
            .unwrap();
        let pay = salaries.iter().find(|one| one.employee_id == new_id).expect("a salary");
        assert_eq!(pay.basic, 6_000_000);
        assert_eq!(pay.effective_from, "2027-01-04".parse().unwrap());

        let candidate = Candidate::find(set.candidate).await.unwrap().unwrap();
        assert_eq!(candidate.status.as_str(), "hired");
        assert!(candidate.email.is_none() && candidate.email_hash.is_none());
        assert!(candidate.phone.is_none() && candidate.phone_hash.is_none());
        assert_eq!(candidate.cv_path, None);
        assert!(candidate.closed_on.is_some());

        let tasks = OnboardingTask::query().get().await.unwrap();
        assert_eq!(tasks.len(), 6);
        // Salary went to payroll, so nobody is asked to enter it.
        assert!(tasks.iter().all(|task| task.amount.is_none()));
        assert!(tasks.iter().all(|task| task.employee_id == new_id));
    })
    .await;
    assert_eq!(trail("ats.candidate_converted").await, 1);
    assert_eq!(published("hrms.ats.candidate_converted.v1").await.len(), 1);

    // The card stays where it is.
    move_card(&app, &office.recruiter, set.requisition, set.candidate, "Screening", "")
        .await
        .await
        .assert_redirect();
    assert_eq!(hired_count(set.requisition).await, 1);
    let application = in_tenant("maju-jaya", async || {
        ApplicationRow::find(set.application).await.unwrap().unwrap()
    })
    .await;
    assert_eq!(application.status, ApplicationStatus::Hired);
}

#[laravel::test(app = create)]
async fn someone_already_on_record_is_refused_and_may_be_linked_without_being_overwritten(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let hr = converter(&app, &platform).await;
    let known = employee("E-50", "Siti A.", "2023-01-02", None).await;
    in_tenant("maju-jaya", async || {
        laravel::model::update!(Employee::query().filter(Employee::id.eq(known)) {
            email: Some("siti@contoh.com".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;
    let before = employees().await.len();

    let matches = page(
        &app,
        &hr,
        &format!("/ats/applications/{}/conversion", set.application),
        "matches",
    )
    .await;
    assert_eq!(matches[0]["id"], known);
    assert_eq!(matches[0]["how"], "email");
    assert_eq!(matches[0]["former"], false);

    let mut other = record("E-100");
    other["email"] = json!("siti.baru@contoh.com");
    // The address the candidate applied with counts, whatever HR types in the form.
    convert(&app, &hr, set.application, &other).await.assert_redirect();
    assert!(refused(&app, &hr, "action").await.contains("sudah tercatat"));
    untouched(set.requisition, before).await;

    let link = json!({ "mode": "link", "employee_id": known, "hire_date": "2027-01-04" });
    converted(&app, &hr, set.application, &link).await;

    let all = employees().await;
    assert_eq!(all.len(), before);
    let kept = all.iter().find(|one| one.id == known).unwrap();
    assert_eq!(kept.full_name, "Siti A.");
    assert_eq!(kept.status, EmployeeStatus::Active);
    assert_eq!(kept.position, None);
    assert_eq!(hired_count(set.requisition).await, 1);
}

#[laravel::test(app = create)]
async fn someone_who_left_is_hired_again_only_when_hr_says_so(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let hr = converter(&app, &platform).await;
    let gone = employee("E-60", "Siti Aminah", "2020-01-06", None).await;
    in_tenant("maju-jaya", async || {
        laravel::model::update!(Employee::query().filter(Employee::id.eq(gone)) {
            email: Some("siti@contoh.com".to_owned()),
            status: EmployeeStatus::Resigned,
        })
        .await
        .unwrap();
    })
    .await;
    let before = employees().await.len();

    convert(&app, &hr, set.application, &record("E-100"))
        .await
        .assert_redirect();
    assert!(refused(&app, &hr, "action").await.contains("pernah"));
    untouched(set.requisition, before).await;

    let mut again = record("E-100");
    again["confirm_former"] = json!(true);
    converted(&app, &hr, set.application, &again).await;
    assert_eq!(employees().await.len(), before + 1);
}

#[laravel::test(app = create)]
async fn a_seat_an_accepted_offer_holds_is_not_given_to_another(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 1).await;
    let offer = made(&app, &office.recruiter, set.application, set.template, 6_000_000, "o-1").await;
    send(&app, &office.recruiter, offer)
        .await
        .assert_redirect_back_without_errors();
    answered(&app, &office.recruiter, offer, "accepted", "")
        .await
        .assert_redirect_back_without_errors();
    let budi = registered(
        &app,
        &office.recruiter,
        "Budi Baru",
        "budi.baru@contoh.com",
        "2026-12-14",
    )
    .await;
    let other = added(&app, &office.recruiter, set.requisition, budi).await;
    move_card(&app, &office.recruiter, set.requisition, budi, "Hired", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    let hr = converter(&app, &platform).await;
    let before = employees().await.len();

    let mut form = record("E-100");
    form["full_name"] = json!("Budi Baru");
    form["email"] = json!("budi.baru@contoh.com");
    // Saying there is no offer does not take a seat somebody else accepted.
    form["confirm_no_offer"] = json!(true);
    convert(&app, &hr, other, &form).await.assert_redirect();
    assert!(refused(&app, &hr, "action").await.contains("Kursi"));
    untouched(set.requisition, before).await;
}

#[laravel::test(app = create)]
async fn a_first_day_already_past_starts_them_as_working(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let hr = converter(&app, &platform).await;

    let mut form = record("E-100");
    form["hire_date"] = json!("2026-12-07");
    converted(&app, &hr, set.application, &form).await;

    let new = employees().await.pop().unwrap();
    assert_eq!(new.status, EmployeeStatus::Active);
    assert_eq!(new.hire_date, Some("2026-12-07".parse().unwrap()));
}

#[laravel::test(app = create)]
async fn the_record_needs_what_every_employee_record_needs(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let hr = converter(&app, &platform).await;
    let before = employees().await.len();

    for (field, value) in [
        ("email", json!("")),
        ("email", json!("bukan-surel")),
        ("employee_number", json!("")),
        ("full_name", json!("")),
        ("employment_type", json!("")),
        ("hire_date", json!("")),
    ] {
        let mut form = record("E-100");
        form[field] = value;
        convert(&app, &hr, set.application, &form).await.assert_redirect();
        refused(&app, &hr, field).await;
    }
    // A number someone holds is said on its field.
    convert(&app, &hr, set.application, &record("E-1"))
        .await
        .assert_redirect();
    refused(&app, &hr, "employee_number").await;
    untouched(set.requisition, before).await;
}

#[laravel::test(app = create)]
async fn a_failure_near_the_end_leaves_no_half_an_employee(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let hr = converter(&app, &platform).await;
    let before = employees().await.len();

    break_writes_to("maju-jaya", "hrms.ats_onboarding_tasks", true);
    convert(&app, &hr, set.application, &record("E-100"))
        .await
        .assert_status(500);
    break_writes_to("maju-jaya", "hrms.ats_onboarding_tasks", false);

    untouched(set.requisition, before).await;
    assert_eq!(trail("ats.candidate_converted").await, 0);
    converted(&app, &hr, set.application, &record("E-100")).await;
}

#[laravel::test(app = create)]
async fn pay_payroll_is_not_told_becomes_a_task_and_the_cv_moves_when_asked(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    office
        .recruiter
        .upload(
            &app,
            &format!("/ats/candidates/{}/cv", set.candidate),
            json!({}),
            "file",
            Attachment::from_data(b"%PDF-1.4 riwayat".to_vec(), "cv siti.pdf"),
        )
        .await
        .assert_redirect_back_without_errors();
    let hr = converter(&app, &platform).await;

    let mut form = record("E-100");
    form["record_salary"] = json!(false);
    form["keep_cv"] = json!(true);
    converted(&app, &hr, set.application, &form).await;

    let new = employees().await.pop().unwrap().id;
    let maju = tenant().await;
    in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&maju);
        let salaries = crate::domains::payroll::ports()
            .payroll()
            .salaries(scope)
            .await
            .unwrap();
        assert!(salaries.iter().all(|one| one.employee_id != new));
        let tasks = OnboardingTask::query().get().await.unwrap();
        let salary: Vec<_> = tasks.iter().filter(|task| task.amount.is_some()).collect();
        assert_eq!(salary.len(), 1);
        assert_eq!(salary[0].amount, Some(6_000_000));

        let papers = EmployeeDocument::query()
            .filter(EmployeeDocument::employee_id.eq(new))
            .get()
            .await
            .unwrap();
        assert_eq!(papers.len(), 1);
        assert_eq!(papers[0].name, "cv siti.pdf");
        // Moved, so recruitment keeps no second copy.
        let candidate = Candidate::find(set.candidate).await.unwrap().unwrap();
        assert!(candidate.cv_path.is_none() && candidate.cv_name.is_none());
    })
    .await;
}

#[laravel::test(app = create)]
async fn only_hr_with_the_right_to_add_employees_converts_and_only_in_their_company(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let form = format!("/ats/applications/{}/conversion", set.application);
    let before = employees().await.len();

    office.recruiter.get(&app, &form).await.assert_forbidden();
    convert(&app, &office.recruiter, set.application, &record("E-100"))
        .await
        .assert_forbidden();
    // Recruitment's keeper without the right to add employees sees why, and can't.
    let keeper = Person::with(
        &app,
        &platform,
        "sub-sari",
        &[permission::ATS_MANAGE, permission::SELF_VIEW],
    )
    .await;
    assert_eq!(page(&app, &keeper, &form, "can").await["create"], false);
    convert(&app, &keeper, set.application, &record("E-100"))
        .await
        .assert_forbidden();
    untouched(set.requisition, before).await;

    // The same number is nobody's application in the other company.
    let hr = converter(&app, &platform).await;
    app.post("/workspace")
        .with_cookies_from(&hr.cookies)
        .form([("tenant", tenant_id("sentosa"))])
        .await
        .assert_redirect();
    // Sari holds nothing there.
    hr.get(&app, &form).await.assert_forbidden();
}

#[laravel::test(app = create)]
async fn a_candidate_not_picked_or_without_consent_is_not_converted(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let requisition = opened(&app, &office, 2, "k-1").await;
    let candidate = siti(&app, &office).await;
    let application = added(&app, &office.recruiter, requisition, candidate).await;
    let hr = converter(&app, &platform).await;
    let before = employees().await.len();
    let mut form = record("E-100");
    form["confirm_no_offer"] = json!(true);

    convert(&app, &hr, application, &form).await.assert_redirect();
    assert!(refused(&app, &hr, "action").await.contains("Hired"));
    untouched(requisition, before).await;

    move_card(&app, &office.recruiter, requisition, candidate, "Hired", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    // Without an accepted offer HR has to say so.
    form["confirm_no_offer"] = json!(false);
    convert(&app, &hr, application, &form).await.assert_redirect();
    assert!(refused(&app, &hr, "confirm_no_offer").await.contains("offer"));
    untouched(requisition, before).await;
    form["confirm_no_offer"] = json!(true);
    converted(&app, &hr, application, &form).await;
}

#[laravel::test(app = create)]
async fn the_other_applications_a_hire_ends_lose_their_interviews_too(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let elsewhere = opened(&app, &office, 1, "k-2").await;
    let other = added(&app, &office.recruiter, elsewhere, set.candidate).await;
    scheduled(&app, &office.recruiter, other, &[office.dewi_id], "i-1").await;

    let hr = converter(&app, &platform).await;
    converted(&app, &hr, set.application, &record("E-100")).await;

    let interviews = page(
        &app,
        &office.recruiter,
        &format!("/ats/applications/{other}"),
        "interviews",
    )
    .await;
    assert_eq!(interviews[0]["cancelled"], true);
}

async fn offer_statuses() -> Vec<OfferStatus> {
    in_tenant("maju-jaya", async || {
        Offer::query()
            .order_by(Offer::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|one| one.status)
            .collect()
    })
    .await
}

/// HR was told yes across a desk: what was still waiting for an answer does not wait on.
#[laravel::test(app = create)]
async fn converting_without_an_accepted_offer_takes_the_waiting_one_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 3).await;
    let recruiter = &office.recruiter;
    let sent = made(&app, recruiter, set.application, set.template, 6_000_000, "o-1").await;
    send(&app, recruiter, sent).await.assert_redirect_back_without_errors();
    let budi = registered(&app, recruiter, "Budi Baru", "budi@contoh.com", "2026-12-14").await;
    let budis = added(&app, recruiter, set.requisition, budi).await;
    let asked = made(&app, recruiter, budis, set.template, 7_000_000, "o-2").await;
    act(&app, recruiter, asked, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();
    for candidate in [set.candidate, budi] {
        move_card(&app, recruiter, set.requisition, candidate, "Hired", "")
            .await
            .await
            .assert_redirect_back_without_errors();
    }

    let hr = converter(&app, &platform).await;
    let mut body = record("E-100");
    body["confirm_no_offer"] = json!(true);
    converted(&app, &hr, set.application, &body).await;
    let mut second = record("E-101");
    second["full_name"] = json!("Budi Baru");
    second["email"] = json!("budi@contoh.com");
    second["confirm_no_offer"] = json!(true);
    converted(&app, &hr, budis, &second).await;

    assert_eq!(offer_statuses().await, [OfferStatus::Withdrawn, OfferStatus::Withdrawn]);
    assert!(
        page(&app, &office.approver, "/approvals", "waiting")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );
    answered(&app, recruiter, sent, "accepted", "").await.assert_redirect();
    assert_eq!(offer_statuses().await[0], OfferStatus::Withdrawn);

    // One left waiting from before this was so takes no answer either.
    in_tenant("maju-jaya", async || {
        laravel::model::update!(Offer::query().filter(Offer::id.eq(sent)) {
            status: OfferStatus::Sent,
        })
        .await
        .unwrap();
    })
    .await;
    answered(&app, recruiter, sent, "accepted", "").await.assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("karyawan"));
    assert_eq!(offer_statuses().await[0], OfferStatus::Sent);
}

#[laravel::test(app = create)]
async fn who_is_on_record_is_for_those_who_may_see_employee_records(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let known = employee("E-50", "Siti A.", "2023-01-02", None).await;
    in_tenant("maju-jaya", async || {
        laravel::model::update!(Employee::query().filter(Employee::id.eq(known)) {
            email: Some("siti@contoh.com".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;
    // Recruitment's keeper by a role of the company's own, with nothing of the employee records.
    let keeper = Person::with(
        &app,
        &platform,
        "sub-sari",
        &[permission::ATS_MANAGE, permission::ATS_RECRUIT, permission::SELF_VIEW],
    )
    .await;
    let path = format!("/ats/applications/{}/conversion", set.application);

    assert_eq!(page(&app, &keeper, &path, "matches").await, json!([]));
    assert_eq!(page(&app, &keeper, &path, "on_record").await, "working");

    in_tenant("maju-jaya", async || {
        laravel::model::update!(Employee::query().filter(Employee::id.eq(known)) {
            status: EmployeeStatus::Resigned,
        })
        .await
        .unwrap();
    })
    .await;
    assert_eq!(page(&app, &keeper, &path, "matches").await, json!([]));
    assert_eq!(page(&app, &keeper, &path, "on_record").await, "former");
}

/// Without the right to identity numbers, a typed one is neither kept nor looked up.
#[laravel::test(app = create)]
async fn a_typed_identity_number_tells_nothing_to_someone_without_the_right(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 2).await;
    let recruiter = &office.recruiter;
    let budi = registered(&app, recruiter, "Budi Baru", "budi@contoh.com", "2026-12-14").await;
    let budis = added(&app, recruiter, set.requisition, budi).await;
    move_card(&app, recruiter, set.requisition, budi, "Hired", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    let hr = converter(&app, &platform).await;
    let mut body = record("E-100");
    body["nik"] = json!("3171234567890001");
    converted(&app, &hr, set.application, &body).await;

    let adder = Person::with(
        &app,
        &platform,
        "sub-sari",
        &[
            permission::ATS_MANAGE,
            permission::ATS_RECRUIT,
            permission::EMPLOYEES_CREATE,
            permission::SELF_VIEW,
        ],
    )
    .await;
    let mut second = record("E-101");
    second["full_name"] = json!("Budi Baru");
    second["email"] = json!("budi@contoh.com");
    second["confirm_no_offer"] = json!(true);
    second["nik"] = json!("3171234567890001");
    converted(&app, &adder, budis, &second).await;
}

/// A number kept without its plus is still the foreign number it was typed as.
#[laravel::test(app = create)]
async fn a_foreign_number_finds_the_employee_who_has_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    office
        .recruiter
        .put(
            &app,
            &format!("/ats/candidates/{}", set.candidate),
            json!({
                "full_name": "Siti Aminah",
                "email": "",
                "phone": "+8613800138000",
                "source": "job_board",
            }),
        )
        .await
        .assert_redirect_back_without_errors();
    let known = employee("E-50", "Siti A.", "2023-01-02", None).await;
    in_tenant("maju-jaya", async || {
        laravel::model::update!(Employee::query().filter(Employee::id.eq(known)) {
            phone: Some("+86 138 0013 8000".to_owned()),
        })
        .await
        .unwrap();
    })
    .await;
    let hr = converter(&app, &platform).await;

    let matches = page(
        &app,
        &hr,
        &format!("/ats/applications/{}/conversion", set.application),
        "matches",
    )
    .await;

    assert_eq!(matches[0]["id"], known);
    assert_eq!(matches[0]["how"], "phone");
}

/// Sari with what it also takes to let someone go.
async fn keeper(app: &Application, platform: &FakePlatform) -> Person {
    Person::with(
        app,
        platform,
        "sub-sari",
        &[
            permission::ATS_MANAGE,
            permission::ATS_RECRUIT,
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_CREATE,
            permission::EMPLOYEES_UPDATE,
            permission::EMPLOYEES_DELETE,
            permission::EMPLOYEES_IMPORT,
            permission::EMPLOYEES_SENSITIVE,
            permission::PAYROLL_MANAGE,
            permission::SELF_VIEW,
        ],
    )
    .await
}

/// The requisition's status and how many it has taken.
async fn standing(requisition: u64) -> (RequisitionStatus, i32) {
    in_tenant("maju-jaya", async || {
        let row = Requisition::find(requisition).await.unwrap().unwrap();

        (row.status, row.hired_count)
    })
    .await
}

struct TakenOn {
    office: Office,
    set: Offering,
    hr: Person,
    employee: u64,
}

/// Siti converted, to start on 4 January 2027, on a requisition of `headcount`.
async fn taken_on(app: &Application, platform: &FakePlatform, headcount: u32) -> TakenOn {
    let office = Box::pin(office(app, platform)).await;
    let set = Box::pin(hired(app, &office, headcount)).await;
    let hr = keeper(app, platform).await;
    Box::pin(converted(app, &hr, set.application, &record("E-100"))).await;
    let employee = employees().await.pop().unwrap().id;

    TakenOn {
        office,
        set,
        hr,
        employee,
    }
}

async fn removed(app: &Application, hr: &Person, employee: u64) {
    app.delete(format!("/employees/{employee}"))
        .with_cookies_from(&hr.cookies)
        .from("/employees")
        .form([("tenant", tenant_id("maju-jaya")), ("reason", "Batal bergabung")])
        .await
        .assert_redirect()
        .assert_session_missing("errors");
}

/// Another candidate of the same requisition, put on the hired stage.
async fn picked(app: &Application, office: &Office, requisition: u64) -> u64 {
    let candidate = registered(app, &office.recruiter, "Budi", "budi@contoh.com", "2026-12-14").await;
    let application = added(app, &office.recruiter, requisition, candidate).await;
    move_card(app, &office.recruiter, requisition, candidate, "Hired", "")
        .await
        .await
        .assert_redirect_back_without_errors();

    application
}

#[laravel::test(app = create)]
async fn a_hire_deleted_before_starting_gives_the_seat_back_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn {
        office,
        set,
        hr,
        employee,
    } = Box::pin(taken_on(&app, &platform, 1)).await;
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Filled, 1));

    Box::pin(removed(&app, &hr, employee)).await;

    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
    assert_eq!(trail("ats.requisition_seat_returned").await, 1);
    // The history stays as it was.
    in_tenant("maju-jaya", async || {
        assert_eq!(Conversion::query().get().await.unwrap().len(), 1);
        let row = ApplicationRow::find(set.application).await.unwrap().unwrap();
        assert_eq!(row.status, ApplicationStatus::Hired);
    })
    .await;

    // The seat is really free: someone else is picked and converted into it.
    let other = Box::pin(picked(&app, &office, set.requisition)).await;
    let mut form = record("E-101");
    form["email"] = json!("budi@contoh.com");
    form["full_name"] = json!("Budi");
    form["confirm_no_offer"] = json!(true);
    Box::pin(converted(&app, &hr, other, &form)).await;
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Filled, 1));
}

/// Fewer can be asked for once someone does not come after all.
#[laravel::test(app = create)]
async fn a_returned_seat_is_no_longer_claimed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn {
        office,
        set,
        hr,
        employee,
    } = Box::pin(taken_on(&app, &platform, 2)).await;
    Box::pin(removed(&app, &hr, employee)).await;
    Box::pin(picked(&app, &office, set.requisition)).await;

    office
        .hr
        .post(
            &app,
            &format!("/ats/requisition-status/{}", set.requisition),
            json!({ "action": "headcount", "headcount": 1 }),
        )
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn a_hire_ended_on_the_form_before_starting_gives_the_seat_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, hr, employee, .. } = Box::pin(taken_on(&app, &platform, 1)).await;
    let mut form = record("E-100");
    form["status"] = json!("resigned");
    form["reason"] = json!("Batal bergabung");

    hr.put(&app, &format!("/employees/{employee}"), form.clone())
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));

    // Saved again, or removed afterwards, nothing more is given back.
    form["status"] = json!("terminated");
    hr.put(&app, &format!("/employees/{employee}"), form)
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    Box::pin(removed(&app, &hr, employee)).await;
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
    assert_eq!(trail("ats.requisition_seat_returned").await, 1);
}

#[laravel::test(app = create)]
async fn a_hire_ended_by_a_file_before_starting_gives_the_seat_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, hr, .. } = Box::pin(taken_on(&app, &platform, 1)).await;
    let file = "employee_number,full_name,email,phone,birth_date,gender,department,position,hire_date,status,address\n\
                E-100,Siti Aminah,siti@contoh.com,,,,,Kasir Senior,2027-01-04,terminated,\n";

    hr.upload(
        &app,
        "/employee-imports",
        json!({}),
        "file",
        Attachment::from_data(file.as_bytes().to_vec(), "karyawan.csv"),
    )
    .await
    .assert_redirect()
    .assert_session_missing("errors");

    assert_eq!(employees().await.pop().unwrap().status, EmployeeStatus::Terminated);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
}

/// An agreed termination whose day comes is applied by the daily job.
#[laravel::test(app = create)]
async fn a_hire_ended_by_the_daily_job_before_starting_gives_the_seat_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, employee, .. } = Box::pin(taken_on(&app, &platform, 1)).await;
    let maju = tenant().await;
    in_tenant("maju-jaya", async || {
        create!(EmploymentChange {
            tenant_id: maju.id,
            employee_id: employee,
            employment_type: EmploymentType::Permanent,
            effective_date: tenancy::today(),
            reason: "Batal bergabung".to_owned(),
            recorded_by_sub: "sub-sari".to_owned(),
            movement: Movement::Termination,
            approval: Approval::Approved,
        })
        .await
        .unwrap();
    })
    .await;

    app.command("employment:apply").await.assert_successful();

    assert_eq!(employees().await.pop().unwrap().status, EmployeeStatus::Terminated);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
}

#[laravel::test(app = create)]
async fn a_hire_deleted_over_the_api_before_starting_gives_the_seat_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, employee, .. } = Box::pin(taken_on(&app, &platform, 1)).await;
    // Sari works in two companies, and the API does not guess which; Budi is in this one only.
    Person::with(&app, &platform, "sub-budi", &[permission::EMPLOYEES_DELETE]).await;
    let _api = bearers();

    api::delete(
        &app,
        "sub-budi",
        &format!("/employees/{employee}"),
        "never-came-0000001",
    )
    .json(json!({ "reason": "Batal bergabung" }))
    .await
    .assert_status(202);

    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
}

#[laravel::test(app = create)]
async fn a_requisition_closed_by_hand_only_counts_one_less(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn {
        office,
        set,
        hr,
        employee,
    } = Box::pin(taken_on(&app, &platform, 2)).await;
    moved(&app, &office.recruiter, set.requisition, "close").await;

    Box::pin(removed(&app, &hr, employee)).await;

    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Closed, 0));
}

#[laravel::test(app = create)]
async fn a_requisition_filled_while_held_goes_back_on_hold(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let hr = keeper(&app, &platform).await;
    moved(&app, &office.recruiter, set.requisition, "hold").await;
    Box::pin(converted(&app, &hr, set.application, &record("E-100"))).await;
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Filled, 1));

    let employee = employees().await.pop().unwrap().id;
    Box::pin(removed(&app, &hr, employee)).await;

    assert_eq!(standing(set.requisition).await, (RequisitionStatus::OnHold, 0));
}

/// Who started was hired, however soon they leave.
#[laravel::test(app = create)]
async fn a_hire_who_started_and_left_still_counts(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let hr = keeper(&app, &platform).await;
    let mut form = record("E-100");
    form["hire_date"] = json!("2026-12-07");
    Box::pin(converted(&app, &hr, set.application, &form)).await;
    let employee = employees().await.pop().unwrap().id;

    Box::pin(removed(&app, &hr, employee)).await;

    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Filled, 1));
    assert_eq!(trail("ats.requisition_seat_returned").await, 0);
}

/// Budi decides what Sari asks for.
async fn decider(app: &Application, platform: &FakePlatform) -> Person {
    Person::with(
        app,
        platform,
        "sub-budi",
        &[permission::EMPLOYEES_VIEW, permission::EMPLOYEES_UPDATE],
    )
    .await
}

/// Sari asks for the employee to leave on `day`, saying whether they never came, and Budi approves.
async fn let_go(
    app: &Application,
    hr: &Person,
    decider: &Person,
    employee: u64,
    movement: &str,
    day: &str,
    never_started: Option<bool>,
) {
    let mut form = json!({
        "movement": movement,
        "employment_type": "permanent",
        "effective_date": day,
        "reason": "Tidak pernah datang",
    });
    if let Some(never_started) = never_started {
        form["never_started"] = json!(never_started);
    }
    hr.post(app, &format!("/employees/{employee}/employment-changes"), form)
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    let asked = in_tenant("maju-jaya", async || {
        EmploymentChange::query()
            .filter(EmploymentChange::employee_id.eq(employee) & EmploymentChange::applied_at.is_null())
            .order_by(EmploymentChange::id.desc())
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    decider
        .put(
            app,
            &format!("/employment-approvals/{}", asked.id),
            json!({ "decision": "approve", "note": "Sudah diperiksa" }),
        )
        .await
        .assert_redirect()
        .assert_session_missing("errors");
}

/// Siti converted with a first day already past, so she is working.
async fn started(app: &Application, platform: &FakePlatform, headcount: u32) -> TakenOn {
    let office = Box::pin(office(app, platform)).await;
    let set = Box::pin(hired(app, &office, headcount)).await;
    let hr = keeper(app, platform).await;
    let mut form = record("E-100");
    form["hire_date"] = json!("2026-12-07");
    Box::pin(converted(app, &hr, set.application, &form)).await;
    let employee = employees().await.pop().unwrap().id;

    TakenOn {
        office,
        set,
        hr,
        employee,
    }
}

async fn status_of(employee: u64) -> EmployeeStatus {
    in_tenant("maju-jaya", async || {
        Employee::find_or_fail(employee).await.unwrap().status
    })
    .await
}

async fn updates() -> Vec<Value> {
    in_tenant("maju-jaya", async || {
        crate::shared::audit::AuditEvent::query()
            .filter(crate::shared::audit::AuditEvent::action.eq("employee.updated".to_owned()))
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| serde_json::to_value(event.meta).unwrap())
            .collect()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_working_hire_marked_as_never_started_gives_the_seat_back_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, hr, employee, .. } = Box::pin(started(&app, &platform, 1)).await;
    let decider = decider(&app, &platform).await;
    assert_eq!(status_of(employee).await, EmployeeStatus::Active);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Filled, 1));

    Box::pin(let_go(
        &app,
        &hr,
        &decider,
        employee,
        "termination",
        "2026-12-14",
        Some(true),
    ))
    .await;

    assert_eq!(status_of(employee).await, EmployeeStatus::Terminated);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
    assert_eq!(trail("ats.requisition_seat_returned").await, 1);
    // HR can trace it from the audit of the change that was applied.
    assert!(updates().await.iter().any(|meta| meta["never_started"] == true));

    // Marked again, or removed afterwards, nothing more is given back.
    Box::pin(let_go(
        &app,
        &hr,
        &decider,
        employee,
        "termination",
        "2026-12-14",
        Some(true),
    ))
    .await;
    Box::pin(removed(&app, &hr, employee)).await;
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
    assert_eq!(trail("ats.requisition_seat_returned").await, 1);
}

#[laravel::test(app = create)]
async fn a_hire_who_left_without_the_mark_still_counts_on_the_form(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, hr, employee, .. } = Box::pin(started(&app, &platform, 1)).await;
    let decider = decider(&app, &platform).await;

    // The box left unticked says the same as no box at all.
    Box::pin(let_go(
        &app,
        &hr,
        &decider,
        employee,
        "termination",
        "2026-12-14",
        Some(false),
    ))
    .await;

    assert_eq!(status_of(employee).await, EmployeeStatus::Terminated);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Filled, 1));
    assert_eq!(trail("ats.requisition_seat_returned").await, 0);
}

#[laravel::test(app = create)]
async fn a_resignation_marked_as_never_started_gives_the_seat_back(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, hr, employee, .. } = Box::pin(started(&app, &platform, 1)).await;
    let decider = decider(&app, &platform).await;

    Box::pin(let_go(
        &app,
        &hr,
        &decider,
        employee,
        "resignation",
        "2026-12-14",
        Some(true),
    ))
    .await;

    assert_eq!(status_of(employee).await, EmployeeStatus::Resigned);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
}

#[laravel::test(app = create)]
async fn a_scheduled_ending_gives_the_seat_back_when_it_is_applied_not_when_it_is_asked_for(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, hr, employee, .. } = Box::pin(started(&app, &platform, 1)).await;
    let decider = decider(&app, &platform).await;

    Box::pin(let_go(
        &app,
        &hr,
        &decider,
        employee,
        "termination",
        "2026-12-20",
        Some(true),
    ))
    .await;
    // Asked for and approved, but its day has not come.
    assert_eq!(status_of(employee).await, EmployeeStatus::Active);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Filled, 1));

    app.travel_to("2026-12-21T02:00:00Z".parse::<laravel::time::Timestamp>().unwrap());
    app.command("employment:apply").await.assert_successful();

    assert_eq!(status_of(employee).await, EmployeeStatus::Terminated);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Open, 0));
    assert_eq!(trail("ats.requisition_seat_returned").await, 1);
}

#[laravel::test(app = create)]
async fn the_mark_on_another_kind_of_change_is_ignored(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let TakenOn { set, hr, employee, .. } = Box::pin(started(&app, &platform, 1)).await;
    let decider = decider(&app, &platform).await;

    Box::pin(let_go(
        &app,
        &hr,
        &decider,
        employee,
        "promotion",
        "2026-12-14",
        Some(true),
    ))
    .await;

    assert_eq!(status_of(employee).await, EmployeeStatus::Active);
    assert_eq!(standing(set.requisition).await, (RequisitionStatus::Filled, 1));
    assert_eq!(trail("ats.requisition_seat_returned").await, 0);
}
