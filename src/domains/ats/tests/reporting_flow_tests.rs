//! The reports and their files, what is written down of publications and costs, and what closes the
//! gaps: ending what is left of a requisition, moving an interview, reminding of a scorecard and the
//! CV without contacts.

use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::conversion_flow_tests::{converted, converter, hired, record};
use super::offer_flow_tests::Offering;
use super::pipeline_flow_tests::{
    Office, added, file, move_card, moved, office, opened, page, registered, scheduled, siti, trail,
};
use super::retention_flow_tests::sign_in_again;
use crate::domains::ats::ApplicationStatus;
use crate::domains::ats::records::Application as ApplicationRow;
use crate::testing::fixtures::workforce::told_to;
use crate::testing::fixtures::{create, in_tenant, platform};

const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n";

fn named<'a>(lines: &'a Value, field: &str, value: &str) -> &'a Value {
    lines
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one[field] == value)
        .unwrap_or_else(|| panic!("no {value} in {lines}"))
}

/// Siti on her way in, Budi turned down at screening, Cici waiting on a stage named like a formula.
pub(super) async fn three_applicants(app: &Application, office: &Office) -> Offering {
    let set = hired(app, office, 2).await;
    let recruiter = &office.recruiter;
    let budi = registered(app, recruiter, "Budi Baru", "budi@contoh.com", "2026-12-14").await;
    added(app, recruiter, set.requisition, budi).await;
    move_card(app, recruiter, set.requisition, budi, "Screening", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    move_card(app, recruiter, set.requisition, budi, "Rejected", "Belum cocok")
        .await
        .await
        .assert_redirect_back_without_errors();
    let cici = registered(app, recruiter, "Cici Baru", "cici@contoh.com", "2026-12-14").await;
    added(app, recruiter, set.requisition, cici).await;
    // A stage named like a formula stays text in a spreadsheet.
    recruiter
        .post(
            app,
            &format!("/ats/pipelines/{}/stages", set.requisition),
            json!({ "name": "=1+1" }),
        )
        .await
        .assert_redirect_back_without_errors();
    move_card(app, recruiter, set.requisition, cici, "=1+1", "")
        .await
        .await
        .assert_redirect_back_without_errors();

    office.asker.get(app, "/ats/reports").await.assert_forbidden();
    office
        .asker
        .get(app, "/ats/report-files/funnel")
        .await
        .assert_forbidden();

    set
}

/// Ten days on, the money spent is written down and Siti becomes an employee.
pub(super) async fn counts_after_the_hire(app: &Application, platform: &FakePlatform, set: &Offering) {
    let (recruiter, _) = sign_in_again(app, platform, "2026-12-24T02:00:00Z").await;
    let cost = json!({
        "source": "job_board",
        "amount": 900_000,
        "spent_on": "2026-12-20",
        "note": "Iklan lowongan",
        "client_key": "c-1",
    });
    recruiter
        .post(app, "/ats/source-costs", cost.clone())
        .await
        .assert_redirect_back_without_errors();
    recruiter
        .post(app, "/ats/source-costs", cost.clone())
        .await
        .assert_redirect_back_without_errors();
    for (field, value) in [
        ("spent_on", json!("2026-12-25")),
        ("amount", json!(0)),
        ("source", json!("tetangga")),
    ] {
        let mut wrong = cost.clone();
        wrong[field] = value;
        wrong["client_key"] = json!("c-2");
        recruiter
            .post(app, "/ats/source-costs", wrong)
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    let hr = converter(app, platform).await;
    converted(app, &hr, set.application, &record("E-100")).await;

    let funnel = page(app, &hr, "/ats/reports", "funnel").await;
    assert_eq!(funnel["applications"], 3);
    let applied = named(&funnel["stages"], "name", "Applied");
    assert_eq!(
        (applied["reached"].as_u64(), applied["rejected"].as_u64()),
        (Some(3), Some(0))
    );
    let screening = named(&funnel["stages"], "name", "Screening");
    assert_eq!(screening["rejected"], 1);
    assert_eq!(screening["drop_off"], 100);

    let report = page(app, &hr, "/ats/reports", "report").await;
    assert_eq!(report["time_to_hire"]["hires"], 1);
    assert_eq!(report["time_to_hire"]["days_from_opening"], 10);
    assert_eq!(report["time_to_hire"]["days_from_application"], 10);
    let board = named(&report["sources"], "source", "job_board");
    assert_eq!(board["applications"], 3);
    assert_eq!(board["hired"], 1);
    assert_eq!(board["conversion"], 33);
    assert_eq!(board["cost"], 900_000);
    assert_eq!(board["cost_per_hire"], 900_000);
    assert_eq!(report["offers"]["sent"], 1);
    assert_eq!(report["offers"]["acceptance"], 100);
    assert_eq!(report["stage_ages"][0]["name"], "=1+1");
    assert_eq!(report["stage_ages"][0]["average_days"], 10);
    assert_eq!(report["opening_ages"][0]["days_open"], 10);
    assert_eq!(report["first_day"]["hires"], 1);
    assert_eq!(report["first_day"]["ready"], 0);
    assert!(!report["late_tasks"].as_array().unwrap().is_empty());
    assert_eq!(
        page(app, &hr, "/ats/reports", "costs").await.as_array().unwrap().len(),
        1
    );

    // Another period counts nothing of these.
    let later = "/ats/reports?from=2027-01-01&to=2027-02-01";
    assert_eq!(page(app, &hr, later, "funnel").await["applications"], 0);
    assert_eq!(page(app, &hr, later, "report").await["time_to_hire"]["hires"], 0);
}

async fn files_and_who_may_read_them(app: &Application, platform: &FakePlatform) {
    let (recruiter, _) = sign_in_again(app, platform, "2026-12-24T03:00:00Z").await;
    assert_eq!(page(app, &recruiter, "/ats/reports", "report").await, Value::Null);
    assert_eq!(page(app, &recruiter, "/ats/reports", "funnel").await["applications"], 3);
    let funnel = recruiter.get(app, "/ats/report-files/funnel").await;
    funnel.assert_ok();
    let funnel = funnel.text();
    assert!(funnel.contains("Screening"), "{funnel}");
    assert!(funnel.contains("'=1+1"), "{funnel}");
    for section in ["sources", "time-to-hire", "ageing", "offers", "onboarding"] {
        recruiter
            .get(app, &format!("/ats/report-files/{section}"))
            .await
            .assert_forbidden();
    }
    let hr = converter(app, platform).await;
    let mut files = vec![funnel];
    for section in ["sources", "time-to-hire", "ageing", "offers", "onboarding"] {
        let answer = hr.get(app, &format!("/ats/report-files/{section}")).await;
        answer.assert_ok();
        assert_eq!(answer.header("cache-control"), Some("no-store"));
        files.push(answer.text());
    }
    assert!(files[1].contains("Situs lowongan,3,1,33,900000,900000"), "{}", files[1]);
    for text in &files {
        for name in ["Siti", "Budi", "Cici", "contoh.com"] {
            assert!(!text.contains(name), "{name} in {text}");
        }
    }
    hr.get(app, "/ats/report-files/semua").await.assert_not_found();
    assert_eq!(trail("ats.report_exported").await, 6);
}

#[laravel::test(app = create)]
async fn the_reports_count_hiring_and_their_files_name_no_person(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    // Each part apart: together they are deeper than one test thread's stack.
    let set = Box::pin(three_applicants(&app, &office)).await;
    Box::pin(counts_after_the_hire(&app, &platform, &set)).await;
    Box::pin(files_and_who_may_read_them(&app, &platform)).await;
}

#[laravel::test(app = create)]
async fn publications_and_costs_are_written_down_by_recruitment(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let recruiter = &office.recruiter;
    let posts = format!("/ats/requisitions/{id}/channel-posts");
    let requisition = format!("/ats/requisitions/{id}");
    let post = json!({
        "channel": "  Job   Street ",
        "link": "https://contoh.com/lowongan/1",
        "posted_on": "2026-12-14",
        "client_key": "p-1",
    });

    for (field, value) in [
        ("link", json!("javascript:alert(1)")),
        ("posted_on", json!("2026-12-15")),
        ("channel", json!("")),
    ] {
        let mut wrong = post.clone();
        wrong[field] = value;
        recruiter
            .post(&app, &posts, wrong)
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    recruiter
        .post(&app, &posts, post.clone())
        .await
        .assert_redirect_back_without_errors();
    recruiter
        .post(&app, &posts, post.clone())
        .await
        .assert_redirect_back_without_errors();
    let listed = page(&app, recruiter, &requisition, "posts").await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["channel"], "Job Street");
    assert_eq!(page(&app, recruiter, &requisition, "can").await["post"], true);

    // Whoever asked for the people sees the requisition, not where recruitment published it.
    assert_eq!(page(&app, &office.asker, &requisition, "posts").await, json!([]));
    office.asker.post(&app, &posts, post.clone()).await.assert_forbidden();
    office
        .asker
        .post(
            &app,
            "/ats/source-costs",
            json!({ "source": "agency", "amount": 1, "spent_on": "2026-12-14" }),
        )
        .await
        .assert_forbidden();

    let row = listed[0]["id"].as_u64().unwrap();
    office
        .asker
        .delete(&app, &format!("{posts}/{row}"))
        .await
        .assert_forbidden();
    recruiter
        .delete(&app, &format!("{posts}/{row}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(page(&app, recruiter, &requisition, "posts").await, json!([]));
    recruiter
        .delete(&app, &format!("{posts}/{row}"))
        .await
        .assert_not_found();
    // Sent twice, it was written down and noted once.
    assert_eq!(trail("ats.channel_post_recorded").await, 1);
    assert_eq!(trail("ats.channel_post_removed").await, 1);
}

#[laravel::test(app = create)]
async fn closing_offers_to_end_what_is_left_and_leaves_who_was_picked(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 2, "k-1").await;
    let recruiter = &office.recruiter;
    let picked = siti(&app, &office).await;
    let picked_application = added(&app, recruiter, id, picked).await;
    move_card(&app, recruiter, id, picked, "Hired", "")
        .await
        .await
        .assert_redirect_back_without_errors();
    let mut others = Vec::new();
    for name in ["Budi", "Cici"] {
        let email = format!("{name}@contoh.com");
        let candidate = registered(&app, recruiter, name, &email, "2026-12-14").await;
        others.push(added(&app, recruiter, id, candidate).await);
    }
    let closures = format!("/ats/requisitions/{id}/closures");
    let requisition = format!("/ats/requisitions/{id}");

    // Nothing is ended while it still recruits.
    recruiter
        .post(&app, &closures, json!({}))
        .await
        .assert_redirect_back_with_errors(&["action"]);
    moved(&app, recruiter, id, "close").await;
    assert_eq!(page(&app, recruiter, &requisition, "remaining").await, 2);
    assert_eq!(page(&app, recruiter, &requisition, "can").await["end_remaining"], true);
    office.asker.post(&app, &closures, json!({})).await.assert_forbidden();

    recruiter
        .post(&app, &closures, json!({}))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(page(&app, recruiter, &requisition, "remaining").await, 0);
    assert_eq!(page(&app, recruiter, &requisition, "can").await["end_remaining"], false);
    in_tenant("maju-jaya", async || {
        for application in others {
            let row = ApplicationRow::find(application).await.unwrap().unwrap();
            assert_eq!(row.status, ApplicationStatus::Rejected);
        }
        let row = ApplicationRow::find(picked_application).await.unwrap().unwrap();
        assert_eq!(row.status, ApplicationStatus::Hired);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_interview_is_moved_and_whoever_has_not_scored_it_is_reminded_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let candidate = siti(&app, &office).await;
    let recruiter = &office.recruiter;
    let application = added(&app, recruiter, id, candidate).await;
    let interview = scheduled(&app, recruiter, application, &[office.dewi_id], "i-1").await;
    let path = format!("/ats/interviews/{interview}");
    let moved_to = json!({
        "date": "2026-12-17",
        "starts": "13:00",
        "ends": "14:00",
        "place": "Ruang 3",
        "note": "Bawa portofolio",
    });

    office.dewi.put(&app, &path, moved_to.clone()).await.assert_forbidden();
    let mut wrong = moved_to.clone();
    wrong["ends"] = json!("12:00");
    recruiter
        .put(&app, &path, wrong)
        .await
        .assert_redirect_back_with_errors(&["ends"]);
    recruiter
        .put(&app, &path, moved_to.clone())
        .await
        .assert_redirect_back_without_errors();
    recruiter
        .put(&app, &path, moved_to.clone())
        .await
        .assert_redirect_back_without_errors();

    let shown = file(&app, recruiter, application, "interviews").await;
    assert_eq!(shown[0]["date"], "2026-12-17");
    assert_eq!(shown[0]["starts"], "13:00");
    assert_eq!(shown[0]["can_move"], true);
    let calendar = office.dewi.get(&app, &format!("{path}/calendar")).await;
    let calendar = calendar.text();
    assert!(calendar.contains("SEQUENCE:1\r\n"), "{calendar}");
    assert!(calendar.contains("DTSTART:20261217T060000Z\r\n"), "{calendar}");
    assert_eq!(trail("ats.interview_rescheduled").await, 1);
    let told: Vec<String> = told_to("sub-dewi").await.into_iter().map(|one| one.0).collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("diubah"), "{told:?}");

    // Not before the interview's day is over.
    app.travel_to("2026-12-17T10:00:00Z".parse::<Timestamp>().unwrap());
    app.command("ats:scorecards-due")
        .await
        .assert_successful()
        .assert_output_contains("0 pengingat scorecard");
    app.travel_to("2026-12-18T01:00:00Z".parse::<Timestamp>().unwrap());
    app.command("ats:scorecards-due")
        .await
        .assert_successful()
        .assert_output_contains("1 pengingat scorecard");
    app.command("ats:scorecards-due")
        .await
        .assert_successful()
        .assert_output_contains("0 pengingat scorecard");
    let told: Vec<String> = told_to("sub-dewi").await.into_iter().map(|one| one.0).collect();
    assert!(told.iter().any(|said| said.contains("enilaian")), "{told:?}");

    let (recruiter, _) = sign_in_again(&app, &platform, "2026-12-18T02:00:00Z").await;
    let dewi = crate::testing::fixtures::workforce::Person::with(
        &app,
        &platform,
        "sub-dewi",
        &[
            crate::shared::auth::access::permission::ATS_EVALUATE,
            crate::shared::auth::access::permission::SELF_VIEW,
        ],
    )
    .await;
    dewi.post(
        &app,
        &format!("{path}/scorecard"),
        json!({ "scores": [4, 4], "note": "" }),
    )
    .await
    .assert_redirect_back_without_errors();
    assert!(
        told_to("sub-dewi")
            .await
            .iter()
            .filter(|told| told.0.contains("enilaian"))
            .all(|told| told.1)
    );
    // Scored, it can no longer be moved.
    let mut again = moved_to.clone();
    again["place"] = json!("Ruang 4");
    recruiter
        .put(&app, &path, again)
        .await
        .assert_redirect_back_with_errors(&["action"]);
}

#[laravel::test(app = create)]
async fn a_cv_without_contacts_is_read_by_those_who_interview_and_nobody_else(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let id = opened(&app, &office, 1, "k-1").await;
    let candidate = siti(&app, &office).await;
    let recruiter = &office.recruiter;
    let application = added(&app, recruiter, id, candidate).await;
    scheduled(&app, recruiter, application, &[office.dewi_id], "i-1").await;
    let theirs = format!("/ats/candidates/{candidate}/shared-cv");
    let shared = format!("/ats/applications/{application}/shared-cv");
    office.dewi.get(&app, &shared).await.assert_not_found();

    recruiter
        .upload(
            &app,
            &theirs,
            json!({}),
            "file",
            Attachment::from_data(PDF.to_vec(), "ringkasan.pdf"),
        )
        .await
        .assert_redirect_back_without_errors();
    let path = in_tenant("maju-jaya", async || {
        crate::domains::ats::records::Candidate::find(candidate)
            .await
            .unwrap()
            .unwrap()
            .shared_cv_path
            .unwrap()
    })
    .await;

    assert_eq!(file(&app, recruiter, application, "candidate").await["shared_cv"], true);
    assert_eq!(
        file(&app, &office.dewi, application, "candidate").await["shared_cv"],
        true
    );
    let taken = office.dewi.get(&app, &shared).await;
    taken.assert_ok();
    assert_eq!(taken.text().as_bytes(), PDF);
    assert_eq!(trail("ats.candidate_cv_downloaded").await, 1);
    // Somebody who interviews nobody here, and the record itself with its contacts.
    office.eko.get(&app, &shared).await.assert_not_found();
    office.dewi.get(&app, &theirs).await.assert_forbidden();
    office
        .dewi
        .get(&app, &format!("/ats/candidates/{candidate}/cv"))
        .await
        .assert_forbidden();

    recruiter
        .delete(&app, &theirs)
        .await
        .assert_redirect_back_without_errors();
    office.dewi.get(&app, &shared).await.assert_not_found();
    assert!(!storage::disk("local").unwrap().exists(&path).await.unwrap());
}
