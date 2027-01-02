//! A period that carries BPJS, PPh 21 and THR: what its lines are, what stays as it was, and what
//! the employee and finance read of it.

use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::common::{Bridge, PERIOD, bridge};
use crate::domains::payroll::delivery::http::responses::withholding_cells;
use crate::domains::payroll::report_payroll::{Filing, WithholdingRow};
use crate::domains::statutory::{Slip, Taxpayer};
use crate::shared::auth::access::permission;
use crate::testing::fixtures::workforce::{Person, joins};
use crate::testing::fixtures::{create, in_tenant, platform, renamed};

const NOVEMBER: &str = "/payroll/cutoffs/2026-11";
const DECEMBER: &str = "/payroll/cutoffs/2026-12";

async fn prop(app: &Application, who: &Person, path: &str, name: &str) -> Value {
    who.get(app, path)
        .await
        .assert_ok()
        .assert_inertia()
        .prop(name)
        .cloned()
        .unwrap_or(Value::Null)
}

/// Someone who keeps the rates and the tax status of the employees.
async fn tax_officer(app: &Application, platform: &sso_sas::testing::FakePlatform) -> Person {
    joins(platform, "sub-tina", "Tina Wulan");
    Person::with(
        app,
        platform,
        "sub-tina",
        &[
            permission::STATUTORY_MANAGE,
            permission::EMPLOYEES_SENSITIVE,
            permission::SELF_VIEW,
        ],
    )
    .await
}

/// Loads the rates, sets the status of both employees, gives both a NIK, and switches the module on.
async fn switch_on(app: &Application, office: &Bridge, tina: &Person, statuses: [&str; 2]) {
    switch_on_without_ids(app, office, tina, statuses).await;
    let andi_id = tina.list(app, "/statutory/employees", "employees").await[0]["id"]
        .as_u64()
        .unwrap();
    // The identity form replaces the whole identity, so the status goes with it.
    for (id, nik, status) in [
        (office.budi_id, "3201123456780004", statuses[0]),
        (andi_id, "3201123456780005", statuses[1]),
    ] {
        let mut body = json!({ "nik": nik, "reason": "Melengkapi data" });
        if !status.is_empty() {
            body["ptkp_status"] = json!(status);
        }
        tina.put(app, &format!("/employees/{id}/identity"), body)
            .await
            .assert_redirect_to(format!("/employees/{id}"));
    }
}

/// The same, with employees who have neither NPWP nor NIK.
async fn switch_on_without_ids(app: &Application, office: &Bridge, tina: &Person, statuses: [&str; 2]) {
    tina.post(app, "/statutory/default-rates", json!({}))
        .await
        .assert_redirect_back_without_errors();
    tina.put(app, "/statutory/settings", json!({ "enabled": true, "risk_class": 1 }))
        .await
        .assert_redirect_back_without_errors();
    let andi_id = tina.list(app, "/statutory/employees", "employees").await[0]["id"]
        .as_u64()
        .unwrap();
    for (id, status) in [(office.budi_id, statuses[0]), (andi_id, statuses[1])] {
        if !status.is_empty() {
            tina.put(app, &format!("/statutory/employees/{id}"), json!({ "status": status }))
                .await
                .assert_redirect_back_without_errors();
        }
    }
}

async fn preview(app: &Application, office: &Bridge, month: &str) {
    office
        .hr
        .post(app, "/payroll/cutoffs", json!({ "month": month }))
        .await
        .assert_redirect_to(format!("/payroll/cutoffs/{month}"));
}

/// The lines of one person on the page of a period as `(component, amount)`.
async fn lines_of(app: &Application, office: &Bridge, month: &str, name: &str) -> Vec<(String, i64)> {
    let employees = prop(app, &office.hr, &format!("/payroll/cutoffs/{month}"), "employees").await;
    let person = employees
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == name)
        .expect("the person");

    person["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            (
                line["component"].as_str().unwrap().to_owned(),
                line["amount"].as_i64().unwrap(),
            )
        })
        .collect()
}

fn person<'a>(employees: &'a Value, name: &str) -> &'a Value {
    employees
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == name)
        .expect("the person")
}

fn amount(lines: &[(String, i64)], component: &str) -> Vec<i64> {
    lines
        .iter()
        .filter(|line| line.0 == component)
        .map(|line| line.1)
        .collect()
}

async fn net_of(app: &Application, office: &Bridge, month: &str, name: &str) -> i64 {
    let employees = prop(app, &office.hr, &format!("/payroll/cutoffs/{month}"), "employees").await;

    employees
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == name)
        .unwrap()["net"]
        .as_i64()
        .unwrap()
}

#[laravel::test(app = create)]
async fn a_month_has_the_bpjs_the_employer_pays_and_the_tax_by_the_monthly_table(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;

    preview(&app, &office, "2026-11").await;
    let budi = lines_of(&app, &office, "2026-11", "Budi Santoso").await;

    assert_eq!(amount(&budi, "base_pay"), [10_000_000]);
    // 1% of 10.000.000 to BPJS Kesehatan, 2% to JHT, 1% to JP.
    assert_eq!(amount(&budi, "bpjs"), [-100_000, -200_000, -100_000]);
    // 10.000.000 and what the employer pays for Kesehatan, JKK and JKM is 10.454.000: the 2,5% row of category A.
    assert_eq!(amount(&budi, "pph21"), [-261_350]);
    // What the employer pays is said and moves nothing.
    assert_eq!(amount(&budi, "employer_contribution"), [0, 0, 0, 0, 0]);
    assert_eq!(
        net_of(&app, &office, "2026-11", "Budi Santoso").await,
        10_000_000 - 400_000 - 261_350
    );
    let andi = lines_of(&app, &office, "2026-11", "Andi Pratama").await;
    // 7.317.800 is in the 1,25% row: 91.472,5, down to the rupiah.
    assert_eq!(amount(&andi, "pph21"), [-91_472]);
    assert_eq!(
        net_of(&app, &office, "2026-11", "Andi Pratama").await,
        7_000_000 - 280_000 - 91_472
    );
    assert_eq!(prop(&app, &office.hr, NOVEMBER, "cutoff").await["total"], 15_967_178);
    assert_eq!(prop(&app, &office.hr, NOVEMBER, "cutoff").await["statutory"], true);

    // The line says how it was figured, with the rate row it used.
    let employees = prop(&app, &office.hr, NOVEMBER, "employees").await;
    let line = person(&employees, "Budi Santoso")["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["component"] == "pph21")
        .unwrap();
    assert_eq!(line["basis"]["category"], "A");
    assert_eq!(line["basis"]["bps"], 250);
    assert_eq!(line["basis"]["rates"][0]["kind"], "ter");
    assert!(line["detail"].as_str().unwrap().contains("kategori A"));
    let memo: i64 = person(&employees, "Budi Santoso")["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["component"] == "employer_contribution")
        .map(|line| line["memo"].as_i64().unwrap())
        .sum();
    assert_eq!(memo, 400_000 + 370_000 + 200_000 + 24_000 + 30_000);
}

#[laravel::test(app = create)]
async fn the_holiday_allowance_is_in_the_pay_and_in_the_gross_of_its_month(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    tina.post(
        &app,
        "/statutory/holidays",
        json!({ "name": "Idul Fitri", "holiday_on": "2026-11-20", "period": "2026-11" }),
    )
    .await
    .assert_redirect_back_without_errors();

    preview(&app, &office, "2026-11").await;
    let budi = lines_of(&app, &office, "2026-11", "Budi Santoso").await;
    let andi = lines_of(&app, &office, "2026-11", "Andi Pratama").await;

    // A full month's wage after twelve months of work; a person's own basic and fixed allowance.
    assert_eq!(amount(&budi, "thr"), [10_000_000]);
    assert_eq!(amount(&andi, "thr"), [7_000_000]);
    // 20.454.000 is in the 9% row of category A, and 14.317.800 in its 6% row.
    assert_eq!(amount(&budi, "pph21"), [-1_840_860]);
    assert_eq!(amount(&andi, "pph21"), [-859_068]);
    let employees = prop(&app, &office.hr, NOVEMBER, "employees").await;
    let line = person(&employees, "Budi Santoso")["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["component"] == "thr")
        .unwrap();
    assert_eq!(
        (line["taxable"].clone(), line["source_type"].clone()),
        (json!(true), json!("thr_event"))
    );
}

#[laravel::test(app = create)]
async fn a_contribution_someone_is_left_out_of_is_not_taken_and_the_company_can_bear_the_tax(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    let andi_id = tina.list(&app, "/statutory/employees", "employees").await[0]["id"]
        .as_u64()
        .unwrap();
    tina.put(
        &app,
        &format!("/statutory/employees/{andi_id}"),
        json!({ "status": "K/0", "left_out[0][kind]": "jp", "left_out[0][reason]": "Melewati usia pensiun" }),
    )
    .await
    .assert_redirect_back_without_errors();
    tina.put(
        &app,
        &format!("/statutory/employees/{}", office.budi_id),
        json!({ "status": "K/0", "tax_borne": true }),
    )
    .await
    .assert_redirect_back_without_errors();

    preview(&app, &office, "2026-11").await;
    let andi = lines_of(&app, &office, "2026-11", "Andi Pratama").await;
    assert_eq!(amount(&andi, "bpjs"), [-70_000, -140_000]);
    assert_eq!(amount(&andi, "employer_contribution").len(), 4);

    let budi = lines_of(&app, &office, "2026-11", "Budi Santoso").await;
    // The tax is figured as for anyone and given back whole, not grossed up.
    assert_eq!(amount(&budi, "pph21"), [-261_350]);
    assert_eq!(amount(&budi, "tax_borne"), [261_350]);
    assert_eq!(
        net_of(&app, &office, "2026-11", "Budi Santoso").await,
        10_000_000 - 400_000
    );
}

#[laravel::test(app = create)]
async fn what_stands_in_the_way_is_said_and_stops_the_lock(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    // Andi has no tax status, and neither has a NPWP or a NIK.
    switch_on_without_ids(&app, &office, &tina, ["K/0", ""]).await;

    preview(&app, &office, "2026-11").await;
    let readiness = prop(&app, &office.hr, NOVEMBER, "readiness").await;
    let blockers = readiness["blockers"].to_string();
    assert!(
        blockers.contains("Status PTKP belum diisi") && blockers.contains("Andi Pratama"),
        "{blockers}"
    );
    assert!(readiness["warnings"].to_string().contains("NPWP"));
    office
        .finance
        .post(&app, &format!("{NOVEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_with_errors(&["period"]);
    assert_eq!(prop(&app, &office.hr, NOVEMBER, "cutoff").await["state"], "preview");
}

#[laravel::test(app = create)]
async fn a_period_before_the_first_rate_names_what_is_missing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    // The salaries start in 2026; give Budi one for 2025, when there was no Jaminan Pensiun cap in the table.
    office
        .finance
        .post(&app, "/payroll/salaries", json!({ "employee_id": office.budi_id, "effective_from": "2024-06-01", "basic": 8_000_000, "fixed_allowance": 2_000_000 }))
        .await
        .assert_redirect_back_without_errors();

    preview(&app, &office, "2025-02").await;
    let readiness = prop(&app, &office.hr, "/payroll/cutoffs/2025-02", "readiness").await;

    assert!(readiness["blockers"].to_string().contains("jp_cap"), "{readiness}");
}

#[laravel::test(app = create)]
async fn installments_are_capped_on_what_is_left_after_bpjs_and_tax(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    // At most 10% of the pay: a million, which is the installment, on a pay of ten million.
    office
        .hr
        .put(
            &app,
            "/cash-advances/policy",
            json!({ "ceiling_months": 3, "max_tenor": 12, "max_open": 1, "min_service_months": 3, "deduction_percent": 10, "interest_bps_per_year": 0, "max_interest_bps": 2400 }),
        )
        .await
        .assert_redirect_back_without_errors();
    preview(&app, &office, "2026-12").await;
    assert_eq!(
        amount(
            &lines_of(&app, &office, "2026-12", "Budi Santoso").await,
            "cash_advance"
        ),
        [-1_000_000]
    );

    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    preview(&app, &office, "2026-12").await;
    let budi = lines_of(&app, &office, "2026-12", "Budi Santoso").await;

    // 400.000 of BPJS comes off first, so a tenth of what is left is 960.000: the installment fails.
    assert_eq!(amount(&budi, "cash_advance"), Vec::<i64>::new());
    let exceptions = prop(&app, &office.hr, DECEMBER, "exceptions").await;
    assert_eq!(exceptions[0]["kind"], "deduction_failed");
}

#[laravel::test(app = create)]
async fn december_settles_the_year_from_the_periods_already_locked(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    preview(&app, &office, "2026-11").await;
    office
        .finance
        .post(&app, &format!("{NOVEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    preview(&app, &office, "2026-12").await;
    let budi = lines_of(&app, &office, "2026-12", "Budi Santoso").await;
    let andi = lines_of(&app, &office, "2026-12", "Andi Pratama").await;

    // The year comes to no tax at all, so November's is given back.
    assert_eq!(amount(&budi, "pph21"), [261_350]);
    assert_eq!(amount(&andi, "pph21"), [91_472]);
    let employees = prop(&app, &office.hr, DECEMBER, "employees").await;
    let line = person(&employees, "Budi Santoso")["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["component"] == "pph21")
        .unwrap();
    assert_eq!(line["basis"]["method"], "annual");
    assert_eq!(line["basis"]["withheld_before"], 261_350);
    assert_eq!(line["basis"]["year_gross"], 21_158_000);
    // The months with nothing locked are said, because their tax and pay are not counted.
    let warnings = prop(&app, &office.hr, DECEMBER, "readiness").await["warnings"].to_string();
    assert!(
        warnings.contains("2026-01") && warnings.contains("2026-10") && !warnings.contains("2026-11"),
        "{warnings}"
    );
}

#[laravel::test(app = create)]
async fn a_locked_period_keeps_its_figures_when_the_rates_change_and_is_given_in_contract_v2(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    preview(&app, &office, "2026-11").await;
    office
        .finance
        .post(&app, &format!("{NOVEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    let locked = lines_of(&app, &office, "2026-11", "Budi Santoso").await;

    // A new table from 1 November: the locked period does not move, whatever the rows say.
    tina.post(
        &app,
        "/statutory/rate-tables",
        json!({ "kind": "ter", "code": "A", "effective_from": "2026-11-01", "text": ";30", "source": "Uji", "verified": true }),
    )
    .await
    .assert_redirect_back_without_errors();
    assert_eq!(lines_of(&app, &office, "2026-11", "Budi Santoso").await, locked);

    office
        .hr
        .post(&app, &format!("{NOVEMBER}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    let export = prop(&app, &office.hr, NOVEMBER, "export").await;
    assert_eq!(export["contract"], "hrms.payroll.cutoff.v2");
    assert!(export["idempotency_key"].as_str().unwrap().ends_with(":2026-11:v1"));
    let document = office.hr.get(&app, &format!("{NOVEMBER}/export?format=json")).await;
    document.assert_ok();
    let payload: Value = serde_json::from_str(&document.text()).unwrap();
    assert_eq!(payload["contract"], "hrms.payroll.cutoff.v2");
    assert_eq!(payload["rule_version"], "hrms.payroll.rules.v2");
    let sum: i64 = payload["employees"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["net"].as_i64().unwrap())
        .sum();
    assert_eq!(sum, payload["total"].as_i64().unwrap());
    let pph = payload["employees"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "Budi Santoso")
        .unwrap()["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["component"] == "pph21")
        .unwrap();
    assert_eq!(pph["basis"]["category"], "A");
    // The checksum is that of the document as it was given.
    let digest: String =
        Sha256::digest(serde_json::to_vec(&crate::domains::payroll::bridge_export::canonical(&payload)).unwrap())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
    assert_eq!(export["checksum"], json!(digest));
    let csv = office.hr.get(&app, &format!("{NOVEMBER}/export")).await.text();
    assert!(csv.contains("Iuran pemberi kerja") && csv.contains("employer_contribution"));
}

#[laravel::test(app = create)]
async fn an_employee_reads_a_payslip_of_a_period_with_tax_and_a_breakdown_of_an_older_one(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    // December, before the module is on, is a breakdown.
    preview(&app, &office, "2026-12").await;
    office
        .finance
        .post(&app, &format!("{DECEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(&app, &format!("{DECEMBER}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        prop(&app, &office.budi, "/payslips/2026-12", "period").await["payslip"],
        false
    );
    assert_eq!(prop(&app, &office.hr, DECEMBER, "cutoff").await["statutory"], false);
    assert_eq!(
        prop(&app, &office.hr, DECEMBER, "export").await["contract"],
        "hrms.payroll.cutoff.v1"
    );

    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    preview(&app, &office, "2026-11").await;
    office
        .finance
        .post(&app, &format!("{NOVEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(&app, &format!("{NOVEMBER}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    let slip = prop(&app, &office.budi, "/payslips/2026-11", "period").await;
    assert_eq!(slip["payslip"], true);
    assert_eq!(slip["net"], 10_000_000 - 400_000 - 261_350);
    assert!(
        slip["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["component"] == "pph21")
    );
    let audited = in_tenant("maju-jaya", async || {
        crate::shared::audit::AuditEvent::query()
            .filter(crate::shared::audit::AuditEvent::action.eq("payroll.payslip_viewed"))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await;
    assert_eq!(audited, 2);
}

#[laravel::test(app = create)]
async fn the_withholding_data_of_a_year_is_for_those_who_keep_tax_and_says_what_it_is_not(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    for month in ["2026-11", "2026-12"] {
        preview(&app, &office, month).await;
        office
            .finance
            .post(&app, &format!("/payroll/cutoffs/{month}/lock"), json!({}))
            .await
            .assert_redirect_back_without_errors();
    }

    office.hr.get(&app, "/payroll/withholding").await.assert_status(403);
    office
        .hr
        .get(&app, "/payroll/withholding/file")
        .await
        .assert_status(403);
    let rows = prop(&app, &tina, "/payroll/withholding?year=2026", "rows").await;
    let budi = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "Budi Santoso")
        .unwrap();
    assert_eq!(budi["settled"], true);
    assert_eq!(
        [
            budi["gross"].as_i64().unwrap(),
            budi["position_cost"].as_i64().unwrap(),
            budi["pension"].as_i64().unwrap(),
            budi["net"].as_i64().unwrap()
        ],
        [21_158_000, 1_057_900, 600_000, 19_500_100]
    );
    assert_eq!(
        (
            budi["ptkp"].clone(),
            budi["taxable"].clone(),
            budi["owed"].clone(),
            budi["withheld"].clone()
        ),
        (json!(58_500_000), json!(0), json!(0), json!(0))
    );

    let file = tina.get(&app, "/payroll/withholding/file?year=2026").await;
    file.assert_ok()
        .assert_download("data-bukti-potong-2026-bukan-dokumen-djp.csv");
    let csv = file.text();
    assert!(
        csv.trim_start_matches('\u{feff}')
            .starts_with("Tahun pajak,Nomor karyawan,Nama,NPWP,NIK,Status PTKP")
    );
    assert!(csv.contains("Budi Santoso") && csv.contains("Bukan bukti potong dan bukan dokumen DJP"));
    let audited = in_tenant("maju-jaya", async || {
        crate::shared::audit::AuditEvent::query()
            .filter(crate::shared::audit::AuditEvent::action.eq("payroll.withholding_exported"))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await;
    assert_eq!(audited, 1);
}

#[test]
fn text_a_spreadsheet_would_run_is_made_harmless_in_the_withholding_file() {
    let row = WithholdingRow {
        employee_number: "=1+1".to_owned(),
        employee_name: "@SUM(A1)".to_owned(),
        taxpayer: Taxpayer::default(),
        nik: "-1".to_owned(),
        npwp: "+62".to_owned(),
        slip: Some(Slip {
            status: "TK/0".to_owned(),
            gross: 1,
            position_cost: 2,
            pension: 3,
            net: 4,
            ptkp: 5,
            taxable: 6,
            owed: 7,
            withheld: 8,
        }),
        filing: Filing::default(),
    };
    let cells = withholding_cells(2026, &row, "Acme").unwrap();

    assert_eq!(&cells[1..5], ["'=1+1", "'@SUM(A1)", "'+62", "'-1"]);
    assert_eq!(cells[6..14], ["1", "2", "3", "4", "5", "6", "7", "8"]);
    assert!(withholding_cells(2026, &WithholdingRow { slip: None, ..row }, "Acme").is_none());
    let _ = PERIOD;
}

// ---------------------------------------------------------------------------------------------
// Fase 10: what decides which tax a person is under, as the period lines and the files have it.
// ---------------------------------------------------------------------------------------------

#[laravel::test(app = renamed)]
async fn the_refusal_of_a_status_the_regulation_does_not_know_names_the_application_as_configured(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;

    tina.put(
        &app,
        &format!("/statutory/employees/{}", office.budi_id),
        json!({ "status": "K/I" }),
    )
    .await
    .assert_redirect_back_with_errors(&["status"]);

    let said = prop(&app, &tina, "/statutory/employees", "errors").await["status"].to_string();
    assert!(
        said.contains("Acme hanya mengenal TK/0") && !said.contains("HRMS"),
        "{said}"
    );
}

#[laravel::test(app = renamed)]
async fn a_warning_that_a_credit_is_not_figured_names_the_application_as_configured(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    tina.put(
        &app,
        &format!("/statutory/employees/{}", office.budi_id),
        json!({ "status": "K/0", "residency": "domestic", "domestic_from": "2026-11-01" }),
    )
    .await
    .assert_redirect_back_without_errors();

    preview(&app, &office, "2026-11").await;

    let warnings = prop(&app, &office.hr, NOVEMBER, "readiness").await["warnings"].to_string();
    assert!(warnings.contains("Acme tidak menghitung kreditnya"), "{warnings}");
    assert!(!warnings.contains("HRMS"), "{warnings}");
}

#[laravel::test(app = renamed)]
async fn the_withholding_files_name_the_application_as_configured(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    for month in ["2026-11", "2026-12"] {
        preview(&app, &office, month).await;
        office
            .finance
            .post(&app, &format!("/payroll/cutoffs/{month}/lock"), json!({}))
            .await
            .assert_redirect_back_without_errors();
    }

    let bpa1 = tina.get(&app, "/payroll/withholding/bpa1?year=2026").await.text();
    let slips = tina.get(&app, "/payroll/withholding/file?year=2026").await.text();

    assert!(bpa1.contains("PPh 21 yang dipotong menurut Acme"), "{bpa1}");
    assert!(bpa1.contains("Zakat tidak dicatat di Acme"), "{bpa1}");
    assert!(bpa1.contains("Data bantu dari Acme."), "{bpa1}");
    assert!(slips.contains("Data bantu dari Acme."), "{slips}");
    assert!(!bpa1.contains("HRMS") && !slips.contains("HRMS"));
}

#[laravel::test(app = create)]
async fn a_status_the_regulation_does_not_know_is_refused_and_says_why(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;

    for status in ["K/I", "K/I/0", "HB/0"] {
        tina.put(
            &app,
            &format!("/statutory/employees/{}", office.budi_id),
            json!({ "status": status }),
        )
        .await
        .assert_redirect_back_with_errors(&["status"]);
    }
}

#[laravel::test(app = create)]
async fn someone_without_npwp_or_nik_pays_a_fifth_more_as_a_line_of_its_own(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on_without_ids(&app, &office, &tina, ["K/0", "K/0"]).await;

    preview(&app, &office, "2026-11").await;
    let budi = lines_of(&app, &office, "2026-11", "Budi Santoso").await;

    assert_eq!(amount(&budi, "pph21"), [-261_350]);
    assert_eq!(amount(&budi, "pph21_surcharge"), [-52_270]);
    assert_eq!(
        net_of(&app, &office, "2026-11", "Budi Santoso").await,
        10_000_000 - 400_000 - 261_350 - 52_270
    );
    // The period carries the components of rule version 4, and says so when it is given.
    office
        .finance
        .post(&app, &format!("{NOVEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(&app, &format!("{NOVEMBER}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    let export = prop(&app, &office.hr, NOVEMBER, "export").await;
    assert_eq!(export["contract"], "hrms.payroll.cutoff.v4");
}

#[laravel::test(app = create)]
async fn a_gross_up_pays_the_tax_as_pay_and_the_period_is_given_in_contract_v4(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    let budi = format!("/statutory/employees/{}", office.budi_id);

    // A gross up is for tax the company bears.
    tina.put(&app, &budi, json!({ "status": "K/0", "gross_up": true }))
        .await
        .assert_redirect_back_with_errors(&["gross_up"]);
    tina.put(
        &app,
        &budi,
        json!({ "status": "K/0", "tax_borne": true, "gross_up": true }),
    )
    .await
    .assert_redirect_back_without_errors();

    preview(&app, &office, "2026-11").await;
    let lines = lines_of(&app, &office, "2026-11", "Budi Santoso").await;
    let allowance = amount(&lines, "tax_allowance");
    let tax = amount(&lines, "pph21");

    // The allowance is the tax itself, and the tax is on the pay with the allowance in it, so it is
    // more than the 261.350 of anyone.
    assert_eq!(allowance.len(), 1);
    assert!(allowance[0] > 261_350);
    assert_eq!(tax, [-allowance[0]]);
    // Nothing is given back as a borne tax, and BPJS is on the wage: what is taken home is the same.
    assert!(amount(&lines, "tax_borne").is_empty());
    assert_eq!(amount(&lines, "bpjs"), [-100_000, -200_000, -100_000]);
    assert_eq!(
        net_of(&app, &office, "2026-11", "Budi Santoso").await,
        10_000_000 - 400_000
    );
    let basis = prop(&app, &office.hr, NOVEMBER, "employees").await;
    let working = person(&basis, "Budi Santoso")["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["component"] == "pph21")
        .unwrap()["basis"]
        .clone();
    assert_eq!(working["gross_up"], true);
    assert_eq!(working["allowance"], allowance[0]);
    assert_eq!(working["gross"].as_i64().unwrap(), 10_454_000 + allowance[0]);

    office
        .finance
        .post(&app, &format!("{NOVEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    office
        .hr
        .post(&app, &format!("{NOVEMBER}/export"), json!({}))
        .await
        .assert_redirect_back_without_errors();
    let document = office.hr.get(&app, &format!("{NOVEMBER}/export?format=json")).await;
    let payload: Value = serde_json::from_str(&document.text()).unwrap();
    assert_eq!(payload["contract"], "hrms.payroll.cutoff.v4");
    assert_eq!(payload["rule_version"], "hrms.payroll.rules.v4");
    let sum: i64 = payload["employees"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["net"].as_i64().unwrap())
        .sum();
    assert_eq!(sum, payload["total"].as_i64().unwrap());
}

#[laravel::test(app = create)]
async fn a_gross_up_of_someone_without_npwp_or_nik_stops_the_lock_and_says_why(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on_without_ids(&app, &office, &tina, ["K/0", "K/0"]).await;
    tina.put(
        &app,
        &format!("/statutory/employees/{}", office.budi_id),
        json!({ "status": "K/0", "tax_borne": true, "gross_up": true }),
    )
    .await
    .assert_redirect_back_without_errors();

    preview(&app, &office, "2026-11").await;
    let readiness = prop(&app, &office.hr, NOVEMBER, "readiness").await;
    let blockers = readiness["blockers"].to_string();
    assert!(blockers.contains("Gross-up tidak dihitung"), "{blockers}");
    office
        .finance
        .post(&app, &format!("{NOVEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_with_errors(&["period"]);
}

#[laravel::test(app = create)]
async fn a_non_resident_pays_pph_26_final_on_the_pay_and_has_no_pph_21_line(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["", "K/0"]).await;
    // No PTKP status is needed: PPh 26 has none.
    tina.put(
        &app,
        &format!("/statutory/employees/{}", office.budi_id),
        json!({ "foreign_national": true, "residency": "foreign" }),
    )
    .await
    .assert_redirect_back_without_errors();

    preview(&app, &office, "2026-11").await;
    let budi = lines_of(&app, &office, "2026-11", "Budi Santoso").await;

    assert_eq!(amount(&budi, "pph26"), [-2_000_000]);
    assert!(amount(&budi, "pph21").is_empty());
    assert!(amount(&budi, "pph21_surcharge").is_empty());
    assert_eq!(
        net_of(&app, &office, "2026-11", "Budi Santoso").await,
        10_000_000 - 400_000 - 2_000_000
    );
    let readiness = prop(&app, &office.hr, NOVEMBER, "readiness").await;
    assert!(readiness["warnings"].to_string().contains("PPh Pasal 26"));
    office
        .finance
        .post(&app, &format!("{NOVEMBER}/lock"), json!({}))
        .await
        .assert_redirect_back_without_errors();

    // PPh 26 is final: it does not count toward the year's PPh 21, and the person has no row in the
    // withholding data of employees.
    let rows = prop(&app, &tina, "/payroll/withholding?year=2026", "rows").await;
    assert!(rows.as_array().unwrap().iter().all(|row| row["name"] != "Budi Santoso"));
}

#[laravel::test(app = create)]
async fn a_loan_below_the_cost_of_fund_is_taxed_as_a_benefit_that_is_not_paid(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    // 12% a year, flat, on 3.000.000 over three months: 30.000 of interest in each installment.
    let office = super::common::bridge_at(&app, &platform, 3_000_000, 3, 1_200).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    preview(&app, &office, "2026-12").await;
    let before = prop(&app, &office.hr, DECEMBER, "employees").await;
    assert!(
        person(&before, "Budi Santoso")["lines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|line| line["component"] != "loan_benefit")
    );

    // The company says its money costs 24% a year: 3.000.000 x 24% / 12 = 60.000 against the 30.000 paid.
    tina.post(
        &app,
        "/statutory/rates",
        json!({
            "kind": "loan_cost_of_fund", "code": "-", "effective_from": "2026-01-01", "value": "24",
            "source": "Biaya dana perusahaan, laporan keuangan 2026", "verified": true
        }),
    )
    .await
    .assert_redirect_back_without_errors();
    preview(&app, &office, "2026-12").await;
    let after = prop(&app, &office.hr, DECEMBER, "employees").await;
    let line = person(&after, "Budi Santoso")["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["component"] == "loan_benefit")
        .expect("the benefit")
        .clone();

    assert_eq!(line["amount"], 0);
    assert_eq!(line["memo"], 30_000);
    assert_eq!(line["taxable"], true);
    assert_eq!(line["basis"]["cost"], 60_000);
    assert_eq!(line["basis"]["interest_paid"], 30_000);
    // Not paid in cash, so the net is only moved by the tax on it.
    let net_before = person(&before, "Budi Santoso")["net"].as_i64().unwrap();
    let net_after = person(&after, "Budi Santoso")["net"].as_i64().unwrap();
    assert!(net_after <= net_before && net_before - net_after < 30_000);
}

#[laravel::test(app = create)]
async fn the_data_for_the_bpa1_template_follows_its_columns_and_leaves_blank_what_is_not_known(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = bridge(&app, &platform).await;
    let tina = tax_officer(&app, &platform).await;
    switch_on(&app, &office, &tina, ["K/0", "K/0"]).await;
    for month in ["2026-11", "2026-12"] {
        preview(&app, &office, month).await;
        office
            .finance
            .post(&app, &format!("/payroll/cutoffs/{month}/lock"), json!({}))
            .await
            .assert_redirect_back_without_errors();
    }

    // Only those who keep tax see it.
    office
        .hr
        .get(&app, "/payroll/withholding/bpa1")
        .await
        .assert_status(403);
    let file = tina.get(&app, "/payroll/withholding/bpa1?year=2026").await;
    file.assert_ok().assert_download("data-bpa1-2026-bukan-dokumen-djp.csv");
    let csv = file.text();
    let text = csv.trim_start_matches('\u{feff}');
    assert!(text.starts_with(
        "Pemberi Kerja Selanjutnya,Masa Pajak Awal,Masa Pajak Akhir,Tahun Pajak,WNI/WNA,No. Paspor,NPWP/NIK,Status PTKP,Posisi,Kode Objek Pajak,Status Bukti Potong"
    ));
    let budi = text.lines().find(|line| line.contains("Budi Santoso")).expect("Budi");
    // Two months of the year, so a part of it; a person of this country; the NIK, and the status.
    assert!(
        budi.starts_with(",11,12,2026,Resident,,3201123456780004,K/0,"),
        "{budi}"
    );
    assert!(budi.contains(",21-100-01,PartialYear,0,"), "{budi}");
    // The pay of two months, and what is left blank is named in the last column.
    assert!(budi.contains(",20000000,No,0,"), "{budi}");
    assert!(budi.contains("Zakat tidak dicatat di HRMS"), "{budi}");
    assert!(budi.contains("Bukan bukti potong dan bukan dokumen DJP"), "{budi}");
    // The breakdown explains the gross the tax was figured on, to the rupiah.
    assert!(!text.contains("Rincian penghasilan berbeda"), "{text}");
    let audited = in_tenant("maju-jaya", async || {
        crate::shared::audit::AuditEvent::query()
            .filter(crate::shared::audit::AuditEvent::action.eq("payroll.withholding_exported"))
            .get()
            .await
            .unwrap()
            .len()
    })
    .await;
    assert_eq!(audited, 1);
}

#[test]
fn the_bpa1_data_is_safe_to_open_in_a_spreadsheet_and_a_year_in_part_is_annualized() {
    use crate::domains::payroll::delivery::http::responses::{BPA1_COLUMNS, bpa1_cells, bpa1_columns};

    let row = WithholdingRow {
        employee_number: "=1+1".to_owned(),
        employee_name: "@SUM(A1)".to_owned(),
        taxpayer: Taxpayer::default(),
        nik: "-1".to_owned(),
        npwp: String::new(),
        slip: Some(Slip {
            status: "TK/0".to_owned(),
            gross: 140_000_000,
            position_cost: 4_000_000,
            pension: 0,
            net: 136_000_000,
            ptkp: 54_000_000,
            taxable: 150_000_000,
            owed: 11_000_000,
            withheld: 11_000_000,
        }),
        filing: Filing {
            first_month: Some(1),
            last_month: Some(8),
            salary: 140_000_000,
            counted_gross: 140_000_000,
            subject_months: Some(8),
            position: Some("+Manajer".to_owned()),
            foreign_national: true,
            withheld: 11_000_000,
            ..Filing::default()
        },
    };
    let cells = bpa1_cells(2024, &row, "Acme").unwrap();

    assert_eq!(cells.len(), BPA1_COLUMNS.len());
    assert!(bpa1_columns("Acme").contains(&"(Bukan kolom templat) PPh 21 yang dipotong menurut Acme".to_owned()));
    assert!(bpa1_columns("Acme").iter().all(|column| !column.contains("{app}")));
    assert!(cells[30].starts_with("Data bantu dari Acme. ") && cells[30].contains("Zakat tidak dicatat di Acme"));
    assert_eq!(cells[4], "Foreign");
    assert_eq!(cells[6], "'-1");
    assert_eq!(cells[8], "'+Manajer");
    assert_eq!(cells[10], "Annualized");
    assert_eq!(cells[11], "8");
    assert_eq!((cells[1].as_str(), cells[2].as_str()), ("1", "8"));
    assert_eq!(cells[12], "140000000");
    assert_eq!(&cells[27..29], ["'=1+1", "'@SUM(A1)"]);
    assert!(cells[30].contains("WNA: isi nomor paspor"));
    // A person who is not settled has no row, and neither has one who was not taxed in the year.
    assert!(bpa1_cells(2024, &WithholdingRow { slip: None, ..row }, "Acme").is_none());
}
