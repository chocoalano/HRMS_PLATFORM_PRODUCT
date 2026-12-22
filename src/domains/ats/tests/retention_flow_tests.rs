//! Keeping and removing candidate data over HTTP and the daily command: nothing goes before its
//! day, what goes is gone, what stays still counts, and no other company's records are touched.

use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;
use sso_sas::testing::FakePlatform;

use super::conversion_flow_tests::{converted, converter, hired, record};
use super::offer_flow_tests::{act, made, offering};
use super::pipeline_flow_tests::{
    Office, added, file, move_card, office, opened, page, published, registered, scheduled, siti, trail,
};
use crate::domains::approvals::{Subject, ports as approval_ports, run_approvals};
use crate::domains::ats::records::{
    Application as ApplicationRow, Candidate, Consent, Conversion, DataRequest, Interview, Offer, Scorecard,
    StageChange,
};
use crate::domains::ats::{ApplicationStatus, CandidateSource, CandidateStatus};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, told_to};
use crate::testing::fixtures::{break_audit, create, in_tenant, platform, tenant_id};

const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n";

/// Moving the clock by days ends the sessions, so whoever acts next signs in again.
pub(super) async fn sign_in_again(app: &Application, platform: &FakePlatform, to: &str) -> (Person, Person) {
    app.travel_to(to.parse::<Timestamp>().unwrap());
    let recruiter = Person::with(
        app,
        platform,
        "sub-rudi",
        &[permission::ATS_RECRUIT, permission::SELF_VIEW],
    )
    .await;
    let hr = Person::with(
        app,
        platform,
        "sub-sari",
        &[permission::ATS_MANAGE, permission::ATS_RECRUIT, permission::SELF_VIEW],
    )
    .await;

    (recruiter, hr)
}

async fn upload(app: &Application, who: &Person, candidate: u64, kind: &str, name: &str) {
    who.upload(
        app,
        &format!("/ats/candidates/{candidate}/{kind}"),
        json!({}),
        "file",
        Attachment::from_data(PDF.to_vec(), name),
    )
    .await
    .assert_redirect_back_without_errors();
}

async fn signed_form(app: &Application, who: &Person, candidate: u64, obtained_on: &str) {
    who.upload(
        app,
        &format!("/ats/candidates/{candidate}/consents"),
        json!({ "method": "uploaded_form", "obtained_on": obtained_on }),
        "evidence",
        Attachment::from_data(PDF.to_vec(), "formulir.pdf"),
    )
    .await
    .assert_redirect_back_without_errors();
}

async fn keep(app: &Application, hr: &Person, months: u32, mode: &str) {
    hr.put(
        app,
        "/ats/retention-settings",
        json!({ "months": months, "mode": mode }),
    )
    .await
    .assert_redirect_back_without_errors();
}

async fn reject(app: &Application, who: &Person, requisition: u64, candidate: u64) {
    move_card(app, who, requisition, candidate, "Rejected", "Belum cocok")
        .await
        .await
        .assert_redirect_back_without_errors();
}

async fn run(app: &Application) -> String {
    let answer = app.command("ats:retention").await;
    answer.assert_successful();

    answer.output().to_owned()
}

async fn record_of(id: u64) -> Option<Candidate> {
    in_tenant("maju-jaya", async || Candidate::find(id).await.unwrap()).await
}

/// Every file path the records of one candidate name.
async fn paths(id: u64) -> Vec<String> {
    in_tenant("maju-jaya", async || {
        let candidate = Candidate::find(id).await.unwrap().unwrap();
        let consents = Consent::query()
            .filter(Consent::candidate_id.eq(id))
            .get()
            .await
            .unwrap();

        [candidate.cv_path, candidate.shared_cv_path]
            .into_iter()
            .chain(consents.into_iter().map(|one| one.evidence_path))
            .flatten()
            .collect()
    })
    .await
}

async fn on_disk(path: &str) -> bool {
    storage::disk("local").unwrap().exists(path).await.unwrap()
}

/// A turned-down candidate of the other company, numbered as the first one of this one.
async fn elsewhere(app: &Application, platform: &FakePlatform) -> u64 {
    // Signing Sari in makes the company known here.
    sign_in_again(app, platform, "2026-12-14T02:00:00Z").await;
    let other = Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("sentosa")),
        create!(Tenant { name: "Sentosa", .. }),
    )
    .await
    .unwrap();

    in_tenant("sentosa", async || {
        create!(Candidate {
            tenant_id: TenantScope::of(&other).id(),
            full_name: "Orang Sentosa".to_owned(),
            source: CandidateSource::Other,
            source_note: "tetap".to_owned(),
            status: CandidateStatus::Rejected,
            talent_pool: false,
            closed_on: Some("2026-12-14".parse::<laravel::time::civil::Date>().unwrap()),
            created_by_sub: "sub-sari".to_owned(),
        })
        .await
        .unwrap()
        .id
    })
    .await
}

/// Siti turned down with everything a process leaves behind.
struct Left {
    requisition: u64,
    siti: u64,
    application: u64,
    interview: u64,
}

async fn turned_down(app: &Application, office: &Office) -> Left {
    let recruiter = &office.recruiter;
    let requisition = opened(app, office, 2, "k-1").await;
    let siti = siti(app, office).await;
    upload(app, recruiter, siti, "cv", "cv siti.pdf").await;
    upload(app, recruiter, siti, "shared-cv", "ringkasan.pdf").await;
    signed_form(app, recruiter, siti, "2026-12-14").await;
    let application = added(app, recruiter, requisition, siti).await;
    let interview = scheduled(app, recruiter, application, &[office.dewi_id], "i-1").await;
    office
        .dewi
        .post(
            app,
            &format!("/ats/interviews/{interview}/scorecard"),
            json!({ "scores": [4, 3], "note": "Siti teliti" }),
        )
        .await
        .assert_redirect_back_without_errors();
    reject(app, recruiter, requisition, siti).await;

    Left {
        requisition,
        siti,
        application,
        interview,
    }
}

#[laravel::test(app = create)]
async fn a_record_is_removed_only_after_its_day_and_nothing_else_with_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let other = elsewhere(&app, &platform).await;
    let (recruiter, hr) = sign_in_again(&app, &platform, "2026-12-14T02:00:00Z").await;
    let set = turned_down(&app, &office).await;
    assert_eq!(set.siti, other, "the two companies number alike");
    let budi = registered(&app, &recruiter, "Budi Baru", "budi@contoh.com", "2026-12-14").await;
    upload(&app, &recruiter, budi, "cv", "cv budi.pdf").await;
    added(&app, &recruiter, set.requisition, budi).await;
    let cici = registered(&app, &recruiter, "Cici Lama", "cici@contoh.com", "2026-12-14").await;
    added(&app, &recruiter, set.requisition, cici).await;
    reject(&app, &recruiter, set.requisition, cici).await;
    keep(&app, &hr, 6, "anonymize").await;

    // A month later Cici agrees to be kept: her six months start again.
    let (recruiter, _) = sign_in_again(&app, &platform, "2027-01-10T02:00:00Z").await;
    recruiter
        .post(
            &app,
            &format!("/ats/candidates/{cici}/consents"),
            json!({ "method": "verbal", "obtained_on": "2027-01-10" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let kept = paths(set.siti).await;
    assert_eq!(kept.len(), 3);
    let budis = paths(budi).await;

    // The last day Siti is kept.
    app.travel_to("2027-06-14T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("0 kandidat dianonimkan, 0 dihapus"));
    assert_eq!(record_of(set.siti).await.unwrap().full_name, "Siti Aminah");
    for path in &kept {
        assert!(on_disk(path).await);
    }

    app.travel_to("2027-06-15T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("1 kandidat dianonimkan, 0 dihapus"));

    for path in &kept {
        assert!(!on_disk(path).await, "{path}");
    }
    let siti = record_of(set.siti).await.unwrap();
    assert_eq!(siti.full_name, "");
    assert!(siti.email.is_none() && siti.email_hash.is_none());
    assert!(siti.phone.is_none() && siti.phone_hash.is_none() && siti.birth_date.is_none());
    assert!(siti.cv_path.is_none() && siti.cv_name.is_none() && siti.shared_cv_path.is_none());
    assert_eq!(siti.status, CandidateStatus::Anonymized);
    // What the reports count stays.
    assert_eq!(siti.source, CandidateSource::JobBoard);
    in_tenant("maju-jaya", async || {
        let application = ApplicationRow::find(set.application).await.unwrap().unwrap();
        assert_eq!(application.status, ApplicationStatus::Rejected);
        let changes = StageChange::query()
            .filter(StageChange::application_id.eq(set.application))
            .get()
            .await
            .unwrap();
        assert!(!changes.is_empty() && changes.iter().all(|one| one.reason.is_none()));
        let interview = Interview::find(set.interview).await.unwrap().unwrap();
        assert_eq!((interview.place.as_str(), interview.note.as_str()), ("", ""));
        let cards = Scorecard::query()
            .filter(Scorecard::application_id.eq(set.application))
            .get()
            .await
            .unwrap();
        assert_eq!(cards.len(), 1);
        assert!(cards[0].note.is_none());
        assert!(
            Consent::query()
                .filter(Consent::candidate_id.eq(set.siti))
                .get()
                .await
                .unwrap()
                .iter()
                .all(|one| one.evidence_path.is_none() && one.evidence_sha256.is_none())
        );
    })
    .await;
    assert_eq!(trail("ats.candidate_anonymized").await, 1);
    let events = published("hrms.ats.candidate_data_removed.v1").await;
    assert_eq!(events.len(), 1);
    assert!(!format!("{:?}", events[0]).contains("Siti"));

    // Somebody still in the process, somebody who agreed again, and the other company's record.
    assert_eq!(record_of(budi).await.unwrap().full_name, "Budi Baru");
    for path in &budis {
        assert!(on_disk(path).await);
    }
    assert_eq!(record_of(cici).await.unwrap().full_name, "Cici Lama");
    let theirs = in_tenant("sentosa", async || Candidate::find(other).await.unwrap().unwrap()).await;
    assert_eq!(theirs.full_name, "Orang Sentosa");
    assert_eq!(theirs.source_note, "tetap");

    // Her name is no longer on the board, and there is nothing to run twice.
    let (recruiter, _) = sign_in_again(&app, &platform, "2027-06-15T03:00:00Z").await;
    let cards = page(
        &app,
        &recruiter,
        &format!("/ats/pipelines/{}", set.requisition),
        "cards",
    )
    .await;
    let gone = cards
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["candidate_id"] == set.siti)
        .unwrap();
    assert_eq!(gone["name"], "Data dihapus");
    assert_eq!(gone["removed"], true);
    // Nothing is left to open, so the board gives no link either.
    for path in [
        format!("/ats/candidates/{}", set.siti),
        format!("/ats/applications/{}", set.application),
    ] {
        recruiter.get(&app, &path).await.assert_not_found();
    }
    assert!(run(&app).await.contains("0 kandidat dianonimkan, 0 dihapus"));

    // Cici's own day comes later.
    app.travel_to("2027-07-10T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("0 kandidat dianonimkan"));
    app.travel_to("2027-07-11T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("1 kandidat dianonimkan"));
    assert_eq!(record_of(cici).await.unwrap().full_name, "");
    assert_eq!(record_of(budi).await.unwrap().full_name, "Budi Baru");
}

#[laravel::test(app = create)]
async fn a_company_that_deletes_leaves_no_row_of_the_person(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let (recruiter, hr) = sign_in_again(&app, &platform, "2026-12-14T02:00:00Z").await;
    let set = turned_down(&app, &office).await;
    let budi = registered(&app, &recruiter, "Budi Baru", "budi@contoh.com", "2026-12-14").await;
    let budis_application = added(&app, &recruiter, set.requisition, budi).await;
    // A record folded into Siti's long ago.
    let maju = crate::testing::fixtures::workforce::tenant().await;
    let folded = in_tenant("maju-jaya", async || {
        create!(Candidate {
            tenant_id: TenantScope::of(&maju).id(),
            full_name: String::new(),
            source: CandidateSource::Other,
            source_note: String::new(),
            status: CandidateStatus::Anonymized,
            talent_pool: false,
            merged_into_id: Some(set.siti),
            created_by_sub: "sub-rudi".to_owned(),
        })
        .await
        .unwrap()
        .id
    })
    .await;
    keep(&app, &hr, 1, "delete").await;
    let kept = paths(set.siti).await;

    app.travel_to("2027-01-14T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("0 kandidat dianonimkan, 0 dihapus"));
    app.travel_to("2027-01-15T02:00:00Z".parse::<Timestamp>().unwrap());

    // A run that cannot finish says so, keeps the record, and the next one finishes it.
    break_audit("maju-jaya", true);
    let failed = app.command("ats:retention").await;
    assert!(!failed.output().contains("1 dihapus"));
    failed.assert_failed();
    break_audit("maju-jaya", false);
    assert!(record_of(set.siti).await.is_some());
    assert!(run(&app).await.contains("0 kandidat dianonimkan, 1 dihapus"));

    for path in &kept {
        assert!(!on_disk(path).await, "{path}");
    }
    assert!(record_of(set.siti).await.is_none());
    assert!(record_of(folded).await.is_none());
    in_tenant("maju-jaya", async || {
        let applications = ApplicationRow::query().get().await.unwrap();
        assert_eq!(
            applications.iter().map(|one| one.id).collect::<Vec<_>>(),
            [budis_application]
        );
        assert!(Interview::query().get().await.unwrap().is_empty());
        assert!(Scorecard::query().get().await.unwrap().is_empty());
        assert!(
            Consent::query()
                .get()
                .await
                .unwrap()
                .iter()
                .all(|one| one.candidate_id == budi)
        );
        assert!(
            StageChange::query()
                .get()
                .await
                .unwrap()
                .iter()
                .all(|one| one.application_id == budis_application)
        );
    })
    .await;
    assert_eq!(trail("ats.candidate_deleted").await, 1);
    assert_eq!(record_of(budi).await.unwrap().full_name, "Budi Baru");
}

#[laravel::test(app = create)]
async fn only_recruitments_keeper_sets_how_long_and_no_longer_than_the_consent_says(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;

    let settings = page(&app, &office.hr, "/ats/retention-settings", "settings").await;
    assert_eq!(settings, json!({ "months": 12, "mode": "anonymize" }));
    office
        .recruiter
        .get(&app, "/ats/retention-settings")
        .await
        .assert_forbidden();
    office
        .recruiter
        .put(
            &app,
            "/ats/retention-settings",
            json!({ "months": 1, "mode": "delete" }),
        )
        .await
        .assert_forbidden();
    for (body, field) in [
        (json!({ "months": 0, "mode": "delete" }), "months"),
        (json!({ "months": 13, "mode": "delete" }), "months"),
        (json!({ "months": 6, "mode": "burn" }), "mode"),
    ] {
        office
            .hr
            .put(&app, "/ats/retention-settings", body)
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    keep(&app, &office.hr, 6, "delete").await;
    keep(&app, &office.hr, 6, "delete").await;
    let settings = page(&app, &office.hr, "/ats/retention-settings", "settings").await;
    assert_eq!(settings, json!({ "months": 6, "mode": "delete" }));
    assert_eq!(trail("ats.retention_settings_saved").await, 1);
}

async fn ask(app: &Application, who: &Person, candidate: u64, kind: &str, on: &str) -> laravel::testing::TestResponse {
    who.post(
        app,
        &format!("/ats/candidates/{candidate}/data-requests"),
        json!({ "kind": kind, "method": "written", "received_on": on }),
    )
    .await
}

async fn requests(candidate: u64) -> Vec<DataRequest> {
    in_tenant("maju-jaya", async || {
        DataRequest::query()
            .filter(DataRequest::candidate_id.eq(candidate))
            .order_by(DataRequest::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

#[laravel::test(app = create)]
async fn a_request_stops_the_process_at_once_and_is_carried_out_at_the_next_run(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;
    let siti = set.candidate;
    upload(&app, recruiter, siti, "cv", "cv siti.pdf").await;
    recruiter
        .put(
            &app,
            &format!("/ats/candidates/{siti}/talent-pool"),
            json!({ "talent_pool": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    scheduled(&app, recruiter, set.application, &[office.dewi_id], "i-1").await;
    // Above the maximum, so it waits for a second person, under her name.
    let offer = made(&app, recruiter, set.application, set.template, 7_000_000, "o-1").await;
    act(&app, recruiter, offer, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert!(told_to("sub-andi").await.iter().any(|told| told.0.contains("Siti")));
    let maju = crate::testing::fixtures::workforce::tenant().await;
    let asked_of = async || {
        in_tenant("maju-jaya", async || {
            let scope = TenantScope::of(&maju);
            run_approvals::of(&approval_ports(), scope, Subject::Offer, &[offer])
                .await
                .unwrap()
        })
        .await
    };
    assert!(asked_of().await.iter().all(|one| one.title.contains("Siti")));
    assert_eq!(asked_of().await.len(), 1);

    ask(&app, recruiter, siti, "erasure", "2026-12-15")
        .await
        .assert_redirect_back_with_errors(&["received_on"]);
    ask(&app, &office.asker, siti, "erasure", "2026-12-14")
        .await
        .assert_forbidden();
    ask(&app, recruiter, siti, "erasure", "2026-12-14")
        .await
        .assert_redirect_back_without_errors();
    // Recorded twice is one request, and the other kind waits its turn.
    ask(&app, recruiter, siti, "erasure", "2026-12-14")
        .await
        .assert_redirect_back_without_errors();
    ask(&app, recruiter, siti, "withdrawal", "2026-12-14")
        .await
        .assert_redirect_back_with_errors(&["kind"]);
    assert_eq!(requests(siti).await.len(), 1);

    let candidate = format!("/ats/candidates/{siti}");
    let shown = page(&app, recruiter, &candidate, "candidate").await;
    assert_eq!(shown["consent_covers"], false);
    assert_eq!(shown["talent_pool"], false);
    assert_eq!(shown["consents"][0]["withdrawn"], true);
    let retention = page(&app, recruiter, &candidate, "retention").await;
    assert_eq!(retention["requests"][0]["state"], "waiting");
    let application = file(&app, recruiter, set.application, "application").await;
    assert_eq!(application["status"], "withdrawn");
    assert_eq!(
        file(&app, recruiter, set.application, "interviews").await[0]["cancelled"],
        true
    );
    assert_eq!(
        file(&app, recruiter, set.application, "offers").await[0]["status"],
        "withdrawn"
    );
    assert_eq!(trail("ats.candidate_data_request_recorded").await, 1);
    assert_eq!(published("hrms.ats.candidate_data_request_recorded.v1").await.len(), 1);
    let waiting = page(&app, &office.hr, "/ats/retention-settings", "waiting").await;
    assert_eq!(waiting[0]["name"], "Siti Aminah");
    let keeper = Person::with(
        &app,
        &platform,
        "sub-andi",
        &[permission::ATS_MANAGE, permission::SELF_VIEW],
    )
    .await;
    let waiting = page(&app, &keeper, "/ats/retention-settings", "waiting").await;
    assert_eq!(waiting[0]["name"], "");
    ask(&app, &keeper, siti, "erasure", "2026-12-14")
        .await
        .assert_forbidden();

    // Written down by mistake: the consent counts again, what ended stays ended.
    let first = requests(siti).await[0].id;
    recruiter
        .delete(&app, &format!("{candidate}/data-requests/{first}"))
        .await
        .assert_redirect_back_without_errors();
    let shown = page(&app, recruiter, &candidate, "candidate").await;
    assert_eq!(shown["consent_covers"], true);
    let application = file(&app, recruiter, set.application, "application").await;
    assert_eq!(application["status"], "withdrawn");

    // A consent from before the request does not undo it; one from that day on does.
    ask(&app, recruiter, siti, "withdrawal", "2026-12-14")
        .await
        .assert_redirect_back_without_errors();
    let consent = format!("{candidate}/consents");
    recruiter
        .post(
            &app,
            &consent,
            json!({ "method": "verbal", "obtained_on": "2026-12-13" }),
        )
        .await
        .assert_redirect_back_with_errors(&["obtained_on"]);
    recruiter
        .post(
            &app,
            &consent,
            json!({ "method": "verbal", "obtained_on": "2026-12-14" }),
        )
        .await
        .assert_redirect_back_without_errors();
    let shown = page(&app, recruiter, &candidate, "candidate").await;
    assert_eq!(shown["consent_covers"], true);
    assert!(requests(siti).await.iter().all(|one| one.cancelled_at.is_some()));

    ask(&app, recruiter, siti, "erasure", "2026-12-14")
        .await
        .assert_redirect_back_without_errors();
    let kept = paths(siti).await;
    assert!(run(&app).await.contains("1 kandidat dianonimkan"));

    for path in &kept {
        assert!(!on_disk(path).await);
    }
    assert!(requests(siti).await.last().unwrap().fulfilled_at.is_some());
    in_tenant("maju-jaya", async || {
        let offer = Offer::find(offer).await.unwrap().unwrap();
        assert!(offer.letter.is_none() && offer.response_reason.is_none());
    })
    .await;
    // Neither the approval nor any bell still names her.
    let asked = asked_of().await;
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].title, "Offer (data kandidat telah dihapus)");
    for sub in ["sub-andi", "sub-rudi", "sub-sari", "sub-dewi"] {
        let told: Vec<String> = told_to(sub).await.into_iter().map(|one| one.0).collect();
        assert!(!told.iter().any(|said| said.contains("Siti")), "{sub}: {told:?}");
    }
}

#[laravel::test(app = create)]
async fn someone_hired_loses_files_and_words_and_keeps_their_record(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    upload(&app, &office.recruiter, set.candidate, "cv", "cv siti.pdf").await;
    signed_form(&app, &office.recruiter, set.candidate, "2026-12-14").await;
    let hr = converter(&app, &platform).await;
    converted(&app, &hr, set.application, &record("E-100")).await;

    // Not moved into the employee record, so the CV waits out its time here.
    let kept = paths(set.candidate).await;
    assert_eq!(kept.len(), 2);
    for path in &kept {
        assert!(on_disk(path).await);
    }
    let (recruiter, _) = sign_in_again(&app, &platform, "2026-12-14T03:00:00Z").await;
    let candidate = format!("/ats/candidates/{}", set.candidate);
    let retention = page(&app, &recruiter, &candidate, "retention").await;
    assert_eq!(retention["kept_until"], "2027-12-14");

    app.travel_to("2027-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("0 berkas karyawan baru"));
    app.travel_to("2027-12-15T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("1 berkas karyawan baru"));

    for path in &kept {
        assert!(!on_disk(path).await);
    }
    let siti = record_of(set.candidate).await.unwrap();
    assert_eq!(siti.full_name, "Siti Aminah");
    assert_eq!(siti.status, CandidateStatus::Hired);
    assert_eq!(siti.purged_on, Some("2027-12-15".parse().unwrap()));
    assert!(siti.cv_path.is_none() && siti.email.is_none());
    in_tenant("maju-jaya", async || {
        let application = ApplicationRow::find(set.application).await.unwrap().unwrap();
        assert_eq!(application.status, ApplicationStatus::Hired);
        assert_eq!(Conversion::query().get().await.unwrap().len(), 1);
        assert!(
            Offer::query()
                .get()
                .await
                .unwrap()
                .iter()
                .all(|one| one.letter.is_none())
        );
    })
    .await;
    assert_eq!(trail("ats.candidate_files_purged").await, 1);
    assert!(run(&app).await.contains("0 berkas karyawan baru"));

    // Something added again starts its own time.
    let (recruiter, _) = sign_in_again(&app, &platform, "2027-12-15T03:00:00Z").await;
    upload(&app, &recruiter, set.candidate, "cv", "cv baru.pdf").await;
    assert!(record_of(set.candidate).await.unwrap().purged_on.is_none());
}

/// Siti a second time, kept apart on purpose.
async fn siti_again(app: &Application, who: &Person) -> u64 {
    let answer = who
        .post(
            app,
            "/ats/candidates",
            json!({
                "full_name": "Siti A",
                "email": "siti@contoh.com",
                "phone": "",
                "source": "agency",
                "method": "written",
                "obtained_on": "2026-12-14",
                "client_key": "twice",
                "allow_duplicate": true,
            }),
        )
        .await;
    answer.assert_status(303);

    answer
        .header("location")
        .and_then(|to| to.strip_prefix("/ats/candidates/"))
        .expect("its own page")
        .parse()
        .unwrap()
}

async fn folding(app: &Application, who: &Person, into: u64, gone: u64) -> laravel::testing::TestResponse {
    who.post(
        app,
        &format!("/ats/candidates/{into}/merges"),
        json!({ "duplicate_id": gone }),
    )
    .await
}

#[laravel::test(app = create)]
async fn records_with_a_waiting_request_are_not_merged_and_what_was_asked_goes_with_the_record_kept(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let recruiter = &office.recruiter;
    let keep = siti(&app, &office).await;
    let other = siti_again(&app, recruiter).await;
    ask(&app, recruiter, other, "erasure", "2026-12-14")
        .await
        .assert_redirect_back_without_errors();

    // Neither way round, or the request is left on an emptied record, or what runs is hung on it.
    for (into, gone) in [(keep, other), (other, keep)] {
        folding(&app, recruiter, into, gone)
            .await
            .assert_redirect_back_with_errors(&["duplicate_id"]);
    }

    // Once nothing waits they are one, with what was ever asked.
    let first = requests(other).await[0].id;
    recruiter
        .delete(&app, &format!("/ats/candidates/{other}/data-requests/{first}"))
        .await
        .assert_redirect_back_without_errors();
    folding(&app, recruiter, keep, other)
        .await
        .assert_redirect_back_without_errors();
    assert!(requests(other).await.is_empty());
    assert_eq!(
        requests(keep).await.iter().map(|one| one.id).collect::<Vec<_>>(),
        [first]
    );

    ask(&app, recruiter, keep, "erasure", "2026-12-14")
        .await
        .assert_redirect_back_without_errors();
    assert!(run(&app).await.contains("1 kandidat dianonimkan"));
    let waiting = in_tenant("maju-jaya", async || {
        DataRequest::query()
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter(|one| one.cancelled_at.is_none() && one.fulfilled_at.is_none())
            .count()
    })
    .await;
    assert_eq!(waiting, 0);
}

#[laravel::test(app = create)]
async fn nothing_is_scored_once_the_data_is_gone(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let (recruiter, hr) = sign_in_again(&app, &platform, "2026-12-14T02:00:00Z").await;
    let requisition = opened(&app, &office, 1, "k-1").await;
    let siti = siti(&app, &office).await;
    let application = added(&app, &recruiter, requisition, siti).await;
    let interview = scheduled(&app, &recruiter, application, &[office.dewi_id], "i-1").await;
    keep(&app, &hr, 1, "anonymize").await;
    // Turned down once the interview is past, so it stays on the record.
    let (recruiter, _) = sign_in_again(&app, &platform, "2026-12-17T02:00:00Z").await;
    reject(&app, &recruiter, requisition, siti).await;
    app.travel_to("2027-01-18T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("1 kandidat dianonimkan"));

    let dewi = Person::with(
        &app,
        &platform,
        "sub-dewi",
        &[permission::ATS_EVALUATE, permission::SELF_VIEW],
    )
    .await;
    dewi.post(
        &app,
        &format!("/ats/interviews/{interview}/scorecard"),
        json!({ "scores": [4, 3], "note": "Siti Aminah teliti" }),
    )
    .await
    .assert_not_found();

    in_tenant("maju-jaya", async || {
        assert!(Scorecard::query().get().await.unwrap().is_empty());
    })
    .await;
}

/// A hired record whose time ran out keeps its page, and takes no more words about the person.
#[laravel::test(app = create)]
async fn nothing_is_scored_once_a_hired_record_was_cleared(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = hired(&app, &office, 1).await;
    let interview = scheduled(&app, &office.recruiter, set.application, &[office.dewi_id], "i-1").await;
    let hr = converter(&app, &platform).await;
    converted(&app, &hr, set.application, &record("E-100")).await;
    app.travel_to("2027-12-15T02:00:00Z".parse::<Timestamp>().unwrap());
    assert!(run(&app).await.contains("1 berkas karyawan baru"));

    let dewi = Person::with(
        &app,
        &platform,
        "sub-dewi",
        &[permission::ATS_EVALUATE, permission::SELF_VIEW],
    )
    .await;
    dewi.post(
        &app,
        &format!("/ats/interviews/{interview}/scorecard"),
        json!({ "scores": [4, 3], "note": "Siti Aminah teliti" }),
    )
    .await
    .assert_redirect_back_with_errors(&["scores"]);

    in_tenant("maju-jaya", async || {
        assert!(Scorecard::query().get().await.unwrap().is_empty());
    })
    .await;
}
