//! The recruitment metrics: counted from applications and offers, never from who applied.

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

use super::audience_tests::{World, day, user, world};
use super::metric_tests::{december, figure};
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::{
    ATS_PIPELINE, ATS_REQUISITIONS, AnalyticsRefusal, Audience, FeedQuery, MetricKey, Reading, Row, Sensitivity,
    Settings, SettingsRepository as _, Value, compute_metrics, dataset, definition, ports, read_dataset,
};
use crate::domains::ats::records::{
    Application as ApplicationRow, Candidate, Conversion, Offer, Requisition, StageChange,
};
use crate::domains::ats::{
    ApplicationStatus, CandidateSource, CandidateStatus, ConversionMode, HiringReason, HistoryEvent, OfferStatus,
    PipelineRepository as _, Ports as _, RequisitionStatus, StageKind, report_recruitment,
};
use crate::domains::organization::records::Department;
use crate::shared::tenancy::TenantScope;
use crate::testing::fixtures::{in_tenant, platform};

/// The names of those who applied, which no row may carry.
pub(super) const APPLICANTS: [&str; 4] = ["Siti Rahayu", "Budi Hartono", "Cici Wulandari", "Dodi Prakoso"];

fn at(text: &str) -> Timestamp {
    format!("{text}T05:00:00Z").parse().unwrap()
}

/// One requisition opened on 1 December with five stages. Siti applied on the 2nd, went to the offer,
/// accepted it on the 8th, and became an employee on the 12th. Budi was turned down at screening.
/// Cici had an offer on the 9th and declined it. Dodi withdrew at the first stage.
pub(super) async fn seed_ats(world: &World) {
    let scope = TenantScope::of(&world.tenant);
    let tenant_id = world.tenant.id;
    in_tenant("maju-jaya", async || {
        let ports = crate::domains::ats::ports();
        let ops = Department::first_where(Department::code.eq("OPS"))
            .await
            .unwrap()
            .unwrap();
        let requisition = create!(Requisition {
            tenant_id: tenant_id,
            number: "REQ-1",
            title: "Staf Operasional",
            department_id: Some(ops.id),
            position_title: "Staf",
            headcount: 2,
            hired_count: 1,
            reason: HiringReason::NewPosition,
            reason_note: "",
            salary_min: 5_000_000,
            salary_max: 7_000_000,
            target_date: day("2027-01-31"),
            status: RequisitionStatus::Open,
            requested_by_sub: "sub-sari",
            requested_by_employee_id: world.dewi,
            filled_while_held: false,
            opened_at: Some(at("2026-12-01")),
            created_at: at("2026-11-28"),
            updated_at: at("2026-12-01"),
        })
        .await
        .unwrap();
        let mut stages = Vec::new();
        for (position, (name, kind)) in [
            ("Applied", StageKind::Active),
            ("Screening", StageKind::Active),
            ("Offering", StageKind::Active),
            ("Hired", StageKind::Hired),
            ("Rejected", StageKind::Rejected),
        ]
        .into_iter()
        .enumerate()
        {
            let stage = ports
                .pipeline()
                .add_stage(scope, requisition.id, name, position as u32 + 1, kind)
                .await
                .unwrap();
            stages.push(stage);
        }
        let stage = |name: &str| stages.iter().find(|one| one.name == name).unwrap();

        // (who, applied on, the way they went, how it ended, the day each step was taken)
        let applicants = [
            (
                APPLICANTS[0],
                "2026-12-02",
                vec!["Applied", "Screening", "Offering", "Hired"],
                ApplicationStatus::Hired,
            ),
            (
                APPLICANTS[1],
                "2026-12-03",
                vec!["Applied", "Screening", "Rejected"],
                ApplicationStatus::Rejected,
            ),
            (
                APPLICANTS[2],
                "2026-12-04",
                vec!["Applied", "Screening", "Offering"],
                ApplicationStatus::Active,
            ),
            (
                APPLICANTS[3],
                "2026-12-05",
                vec!["Applied"],
                ApplicationStatus::Withdrawn,
            ),
        ];
        let mut applications = Vec::new();
        for (name, on, path, status) in applicants {
            let candidate = create!(Candidate {
                tenant_id: tenant_id,
                full_name: name,
                source: CandidateSource::Referral,
                source_note: "Teman kantor",
                status: CandidateStatus::Active,
                talent_pool: false,
                created_by_sub: "sub-sari",
                created_at: at(on),
                updated_at: at(on),
            })
            .await
            .unwrap();
            let last = stage(path.last().unwrap());
            let application = create!(ApplicationRow {
                tenant_id: tenant_id,
                candidate_id: candidate.id,
                requisition_id: requisition.id,
                stage_id: last.id,
                status: status,
                version: 1,
                changed_at: at(on),
                created_at: at(on),
                updated_at: at(on),
            })
            .await
            .unwrap();
            let mut from: Option<&str> = None;
            for step in &path {
                create!(StageChange {
                    tenant_id: tenant_id,
                    application_id: application.id,
                    event: if from.is_none() {
                        HistoryEvent::Added
                    } else {
                        HistoryEvent::Moved
                    },
                    from_stage_name: from.map(str::to_owned),
                    to_stage_id: stage(step).id,
                    to_stage_name: *step,
                    by_sub: "sub-sari",
                    at: at(on),
                })
                .await
                .unwrap();
                from = Some(step);
            }
            applications.push((candidate.id, application.id));
        }
        for (index, application, status, sent) in [
            (0, applications[0].1, OfferStatus::Accepted, "2026-12-08"),
            (2, applications[2].1, OfferStatus::Declined, "2026-12-09"),
        ] {
            create!(Offer {
                tenant_id: tenant_id,
                application_id: application,
                version: 1,
                status: status,
                job_title: "Staf",
                salary: 6_000_000,
                start_date: day("2027-01-04"),
                expires_on: day("2026-12-20"),
                template_id: 1,
                created_by_sub: "sub-sari",
                sent_by_sub: Some("sub-sari"),
                sent_at: Some(at(sent)),
                created_at: at(sent),
                updated_at: at(sent),
            })
            .await
            .unwrap();
            let _ = index;
        }
        create!(Conversion {
            tenant_id: tenant_id,
            application_id: applications[0].1,
            candidate_id: applications[0].0,
            requisition_id: requisition.id,
            employee_id: world.hana,
            mode: ConversionMode::Created,
            start_date: day("2027-01-04"),
            converted_by_sub: "sub-sari",
            created_at: at("2026-12-12"),
            updated_at: at("2026-12-12"),
        })
        .await
        .unwrap();
    })
    .await;
}

async fn with_threshold(world: &World, threshold: u8) {
    let settings = Settings {
        privacy_threshold: threshold,
        ..Settings::default()
    };
    in_tenant("maju-jaya", async || {
        PostgresSettingsRepository
            .save(TenantScope::of(&world.tenant), &settings)
            .await
            .unwrap();
    })
    .await;
}

fn report_period() -> report_recruitment::Period {
    report_recruitment::Period {
        from: day("2026-12-01"),
        to: day("2026-12-31"),
    }
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn ats_datasets_contain_no_candidate_names_or_contacts(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_ats(&world).await;
    let user = user("sub-sari").await;

    // By the shape: no field that could name or reach a candidate.
    for spec in [&ATS_REQUISITIONS, &ATS_PIPELINE] {
        for field in spec.fields {
            for banned in [
                "candidate",
                "full",
                "email",
                "phone",
                "contact",
                "cv",
                "birth",
                "address",
                "note",
                "reason",
                "salary",
                "source",
            ] {
                assert!(!field.name.contains(banned), "{} offers {}", spec.key, field.name);
            }
            assert_ne!(field.name, "name", "{}", spec.key);
        }
        assert!(spec.class() < Sensitivity::Sensitive, "{}", spec.key);
        assert_eq!(spec.floor, Audience::Company, "{}", spec.key);
    }
    // And by what is there: not one value of a row says who applied.
    for spec in [&ATS_REQUISITIONS, &ATS_PIPELINE] {
        let rows: Vec<Row> = in_tenant("maju-jaya", async || {
            read_dataset::run(&ports(), &world.tenant, &user, spec, &FeedQuery::new(december()))
                .await
                .unwrap()
                .unwrap()
                .rows
        })
        .await;
        assert!(!rows.is_empty(), "{} has no row", spec.key);
        for row in &rows {
            let said = format!("{row:?}");
            for name in APPLICANTS {
                assert!(
                    !said.contains(name) && !said.contains(name.split(' ').next().unwrap()),
                    "{said}"
                );
            }
        }
    }
    assert_eq!(dataset("ats.requisitions"), Some(&ATS_REQUISITIONS));
    assert_eq!(dataset("ats.pipeline"), Some(&ATS_PIPELINE));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn time_to_hire_matches_report_recruitment(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_ats(&world).await;
    let scope = TenantScope::of(&world.tenant);

    let made = figure(&world, "sub-sari", MetricKey::TimeToHire, december())
        .await
        .unwrap();
    let report = in_tenant("maju-jaya", async || {
        report_recruitment::overview(&crate::domains::ats::ports(), scope, report_period())
            .await
            .unwrap()
    })
    .await;

    // Opened on the 1st, and the one who accepted became an employee on the 12th.
    assert_eq!(report.time_to_hire.days_from_opening, Some(11));
    assert_eq!(made.reading, Reading::Elapsed(report.time_to_hire.days_from_opening));
    assert_eq!(made.lineage.dataset, "ats.pipeline");
    // A month in which nobody was taken on says so, and is not a nought.
    let january = super::payroll_metric_tests::january();
    assert_eq!(
        figure(&world, "sub-sari", MetricKey::TimeToHire, january)
            .await
            .unwrap()
            .reading,
        Reading::Elapsed(None)
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn offer_acceptance_matches_report_recruitment(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_ats(&world).await;
    let scope = TenantScope::of(&world.tenant);

    let made = figure(&world, "sub-sari", MetricKey::OfferAcceptanceRate, december())
        .await
        .unwrap();
    let report = in_tenant("maju-jaya", async || {
        report_recruitment::overview(&crate::domains::ats::ports(), scope, report_period())
            .await
            .unwrap()
    })
    .await;

    // One accepted, one declined: half. The report shows whole percents; the figure, one decimal.
    assert_eq!(report.offers.acceptance, 50);
    assert_eq!(made.reading, Reading::Rate(50.0));
    assert_eq!((report.offers.accepted, report.offers.declined), (1, 1));
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn the_funnel_is_that_of_the_report_and_hides_what_is_too_small(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_ats(&world).await;
    let scope = TenantScope::of(&world.tenant);
    with_threshold(&world, 3).await;

    let made = figure(&world, "sub-sari", MetricKey::FunnelConversion, december())
        .await
        .unwrap();
    let report = in_tenant("maju-jaya", async || {
        report_recruitment::funnel(&crate::domains::ats::ports(), scope, report_period())
            .await
            .unwrap()
    })
    .await;

    let Reading::Funnel(stages) = made.reading else {
        panic!("a funnel");
    };
    // The same stages in the same order, and as many applications on each.
    let ours: Vec<(&str, u64)> = stages
        .iter()
        .map(|stage| (stage.name.as_str(), stage.reached.exact().unwrap_or(0)))
        .collect();
    let theirs: Vec<(&str, u64)> = report
        .stages
        .iter()
        .map(|stage| (stage.name.as_str(), stage.reached as u64))
        .collect();
    // Of the four who applied, three got as far as screening, and two as far as the offer: with a
    // threshold of three, the offer stage is too few to say.
    assert_eq!(report.applications, 4);
    assert_eq!(stages[0].rate, Some(100.0));
    assert_eq!(stages[1].rate, Some(75.0));
    for (one, other) in ours.iter().zip(&theirs) {
        if one.1 > 0 {
            assert_eq!(one, other);
        }
    }
    assert!(stages.iter().any(|stage| stage.rate.is_none()), "{stages:?}");

    // At the usual threshold even the whole intake of four is too few to say, and the rates are not there.
    with_threshold(&world, 5).await;
    let hidden = figure(&world, "sub-sari", MetricKey::FunnelConversion, december())
        .await
        .unwrap();
    let Reading::Funnel(stages) = hidden.reading else {
        panic!("a funnel");
    };
    assert!(
        stages
            .iter()
            .all(|stage| stage.rate.is_none() && stage.reached.exact().is_none())
    );
}

#[laravel::test(app = crate::testing::fixtures::create)]
async fn recruitment_metrics_are_for_the_company_only(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let world = world(&app, &platform).await;
    seed_ats(&world).await;

    for key in [
        MetricKey::TimeToHire,
        MetricKey::OfferAcceptanceRate,
        MetricKey::FunnelConversion,
    ] {
        for sub in ["sub-cabang", "sub-dewi", "sub-eko", "sub-tamu"] {
            assert_eq!(
                figure(&world, sub, key, december()).await.map(|one| one.reading),
                Err(AnalyticsRefusal::BeyondScope),
                "{sub} {key:?}"
            );
        }
    }
}

fn pipeline_row(
    application: i64,
    stage: Option<(&str, i64)>,
    ended: bool,
    status: &str,
    applied: &str,
    hired: Option<&str>,
    offer: Option<(&str, &str)>,
) -> Row {
    let date = |text: &str| Value::Date(day(text));
    Row::new([
        ("application_id", Value::Int(application)),
        ("requisition_id", Value::Int(1)),
        ("requisition_number", Value::Text("REQ-1".to_owned())),
        ("department", Value::Null),
        ("status", Value::Text(status.to_owned())),
        ("applied_on", date(applied)),
        ("hired_on", hired.map_or(Value::Null, date)),
        ("opened_on", date("2026-12-01")),
        (
            "stage",
            stage.map_or(Value::Null, |(name, _)| Value::Text(name.to_owned())),
        ),
        (
            "stage_position",
            stage.map_or(Value::Null, |(_, position)| Value::Int(position)),
        ),
        ("ended_here", Value::Bool(ended)),
        (
            "offer_status",
            offer.map_or(Value::Null, |(status, _)| Value::Text(status.to_owned())),
        ),
        ("offer_sent_on", offer.map_or(Value::Null, |(_, on)| date(on))),
    ])
}

#[test]
fn days_are_averaged_across_those_taken_on_and_rounded_to_the_nearest() {
    let hired = |id: i64, on: &str| pipeline_row(id, Some(("Hired", 4)), true, "hired", "2026-12-02", Some(on), None);
    let compute = |rows: &[Row]| compute_metrics::compute(definition(MetricKey::TimeToHire), rows, december(), 5);

    // 11 and 20 days from the opening: 15.5, which is 16 as the report rounds.
    assert_eq!(
        compute(&[hired(1, "2026-12-12"), hired(2, "2026-12-21")]),
        Ok(Reading::Elapsed(Some(16)))
    );
    // One row for each stage an application stood on does not count a hire twice.
    let twice = [
        hired(1, "2026-12-12"),
        pipeline_row(
            1,
            Some(("Offering", 3)),
            false,
            "hired",
            "2026-12-02",
            Some("2026-12-12"),
            None,
        ),
    ];
    assert_eq!(compute(&twice), Ok(Reading::Elapsed(Some(11))));
    // Taken on outside the period: not in it.
    assert_eq!(compute(&[hired(1, "2027-01-05")]), Ok(Reading::Elapsed(None)));
}

#[test]
fn an_offer_that_ran_out_counts_against_the_rate_as_the_report_has_it() {
    let offer = |id: i64, status: &str| {
        pipeline_row(
            id,
            None,
            false,
            "active",
            "2026-12-02",
            None,
            Some((status, "2026-12-09")),
        )
    };
    let rate = |rows: &[Row]| compute_metrics::compute(definition(MetricKey::OfferAcceptanceRate), rows, december(), 5);

    assert_eq!(
        rate(&[
            offer(1, "accepted"),
            offer(2, "declined"),
            offer(3, "expired"),
            offer(4, "no_response")
        ]),
        Ok(Reading::Rate(25.0))
    );
    // Still waiting, or taken back, is not an answer.
    assert_eq!(
        rate(&[offer(1, "accepted"), offer(2, "sent"), offer(3, "withdrawn")]),
        Ok(Reading::Rate(100.0))
    );
    assert_eq!(rate(&[]), Ok(Reading::Rate(0.0)));
}
