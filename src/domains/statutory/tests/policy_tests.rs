//! The arithmetic against the official worked examples (PP 58/2023 explanation of article 2 and
//! the appendix of PMK 168/2023), and against properties it must keep.

use std::collections::HashSet;

use laravel::time::civil::date;

use crate::domains::statutory::{
    ContributionKind, Kept, Lent, Method, Month, PTKP_STATUSES, RateKind, RateSet, Taxable, ThrEvent, Worker, Ytd,
    assess, category, completed_months, contributions, defaults, pph21, tax_on, thr,
};

fn rates() -> RateSet {
    RateSet::on(&defaults(), date(2026, 12, 31))
}

fn monthly(status: &str, gross: i64) -> i64 {
    let input = Taxable {
        status,
        gross,
        pension: 0,
        months: 1,
        last: false,
        before: Ytd::default(),
        subject_months: 12,
    };

    pph21(&rates(), &input).expect("rates").tax
}

#[test]
fn a_status_belongs_to_the_category_of_the_regulation() {
    for status in ["TK/0", "TK/1", "K/0"] {
        assert_eq!(category(status), Some("A"), "{status}");
    }
    for status in ["TK/2", "TK/3", "K/1", "K/2"] {
        assert_eq!(category(status), Some("B"), "{status}");
    }
    assert_eq!(category("K/3"), Some("C"));
    assert_eq!(category("K/I/0"), None);
    for status in PTKP_STATUSES {
        assert!(category(status).is_some());
    }
}

#[test]
fn the_monthly_table_gives_the_tax_of_the_official_examples() {
    // PP 58/2023 explanation: K/0 earning 10.000.000 is in category A at 2%.
    assert_eq!(monthly("K/0", 10_000_000), 200_000);
    // PMK 168/2023, a civil servant in category B (K/1).
    assert_eq!(monthly("K/1", 10_545_000), 158_175);
    assert_eq!(monthly("K/1", 10_281_000), 154_215);
    assert_eq!(monthly("K/1", 10_479_000), 157_185);
    assert_eq!(monthly("K/1", 10_017_000), 150_255);
    assert_eq!(monthly("K/1", 10_083_000), 151_245);
    assert_eq!(monthly("K/1", 20_034_000), 1_602_720);
    assert_eq!(monthly("K/1", 12_017_000), 360_510);
    assert_eq!(monthly("K/1", 10_347_000), 155_205);
    assert_eq!(monthly("K/1", 8_945_000), 89_450);
    assert_eq!(monthly("K/1", 17_090_000), 1_196_300);
    // PMK 168/2023, an employee of a company in category A.
    assert_eq!(monthly("TK/0", 30_080_000), 3_910_400);
    assert_eq!(monthly("TK/0", 35_080_000), 4_911_200);
    assert_eq!(monthly("TK/0", 50_080_000), 9_014_400);
    // Those who joined and left in the year.
    assert_eq!(monthly("TK/0", 15_500_000), 1_085_000);
    assert_eq!(monthly("TK/0", 17_500_000), 1_400_000);
    assert_eq!(monthly("TK/0", 22_500_000), 2_025_000);
}

fn december(status: &str, gross: i64, pension: i64, months: u32, before: Ytd) -> crate::domains::statutory::Pph21 {
    let input = Taxable {
        status,
        gross,
        pension,
        months,
        last: true,
        before,
        subject_months: 12,
    };

    pph21(&rates(), &input).expect("rates")
}

#[test]
fn december_settles_the_year_as_pp_58_explains() {
    // K/0, 10.000.000 a month, 100.000 of pension a month, 200.000 taken for eleven months.
    let before = Ytd {
        gross: 110_000_000,
        pension: 1_100_000,
        withheld: 2_200_000,
    };
    let figured = december("K/0", 10_000_000, 100_000, 12, before);
    let Method::Annual(annual) = &figured.method else {
        panic!("a year is settled by the scale");
    };

    assert_eq!(annual.gross, 120_000_000);
    assert_eq!(annual.position_cost, 6_000_000);
    assert_eq!(annual.pension, 1_200_000);
    assert_eq!(annual.net, 112_800_000);
    assert_eq!(annual.ptkp, 58_500_000);
    assert_eq!(annual.taxable, 54_300_000);
    assert_eq!(annual.tax, 2_715_000);
    assert_eq!(figured.tax, 515_000);
}

#[test]
fn december_of_a_civil_servant_in_category_b() {
    // PMK 168/2023: yearly gross 135.521.000, position cost 6.000.000, K/1.
    let before = Ytd {
        gross: 125_521_000,
        pension: 0,
        withheld: 3_359_085,
    };
    let figured = december("K/1", 10_000_000, 0, 12, before);
    let Method::Annual(annual) = &figured.method else {
        panic!("annual");
    };

    assert_eq!(annual.net, 129_521_000);
    assert_eq!(annual.taxable, 66_521_000);
    assert_eq!(annual.tax, 3_978_150);
    assert_eq!(figured.tax, 619_065);
}

#[test]
fn december_with_pension_and_zakat_as_in_pmk_168() {
    // PMK 168/2023, K/0 in category A: gross 450.960.000, pension 1.200.000 and zakat 2.400.000. The
    // module does not keep zakat, so it is folded into the pension of the call.
    let before = Ytd {
        gross: 360_880_000,
        pension: 3_300_000,
        withheld: 50_120_000,
    };
    let figured = december("K/0", 90_080_000, 300_000, 12, before);
    let Method::Annual(annual) = &figured.method else {
        panic!("annual");
    };

    assert_eq!(annual.net, 441_360_000);
    assert_eq!(annual.taxable, 382_860_000);
    assert_eq!(annual.tax, 64_715_000);
    assert_eq!(figured.tax, 14_595_000);
}

#[test]
fn someone_who_joined_in_the_year_gets_the_months_of_the_cap_and_the_whole_ptkp() {
    // PMK 168/2023: joined 1 September, 15.500.000 a month, 100.000 of pension. September to
    // November took 1.085.000 each; the position cost is 4 months at the most.
    let before = Ytd {
        gross: 46_500_000,
        pension: 300_000,
        withheld: 3_255_000,
    };
    let figured = december("TK/0", 15_500_000, 100_000, 4, before);
    let Method::Annual(annual) = &figured.method else {
        panic!("annual");
    };

    assert_eq!(annual.gross, 62_000_000);
    assert_eq!(annual.position_cost, 2_000_000);
    assert_eq!(annual.net, 59_600_000);
    assert_eq!(annual.ptkp, 54_000_000);
    assert_eq!(annual.taxable, 5_600_000);
    assert_eq!(annual.tax, 280_000);
    assert_eq!(figured.tax, -2_975_000);
}

#[test]
fn someone_who_stops_before_the_year_ends_is_settled_in_their_last_month() {
    // PMK 168/2023: left on 1 September, 17.500.000 a month, 100.000 of pension. January to July
    // took 1.400.000 each; August is the last month.
    let before = Ytd {
        gross: 122_500_000,
        pension: 700_000,
        withheld: 9_800_000,
    };
    let figured = december("TK/0", 17_500_000, 100_000, 8, before);
    let Method::Annual(annual) = &figured.method else {
        panic!("annual");
    };

    assert_eq!(annual.gross, 140_000_000);
    assert_eq!(annual.position_cost, 4_000_000);
    assert_eq!(annual.net, 135_200_000);
    assert_eq!(annual.taxable, 81_200_000);
    assert_eq!(annual.tax, 6_180_000);
    assert_eq!(figured.tax, -3_620_000);
}

#[test]
fn the_taxable_income_is_rounded_down_to_the_thousand() {
    let figured = december("TK/0", 80_000_999, 0, 1, Ytd::default());
    let Method::Annual(annual) = &figured.method else {
        panic!("annual");
    };

    // 80.000.999 less 500.000 of position cost less 54.000.000.
    assert_eq!(annual.net - annual.ptkp, 25_500_999);
    assert_eq!(annual.taxable, 25_500_000);
}

#[test]
fn the_layers_of_the_scale_add_up() {
    let layers: Vec<_> = rates().table(RateKind::TaxLayer, "-").expect("layers").to_vec();

    assert_eq!(tax_on(0, &layers), 0);
    assert_eq!(tax_on(60_000_000, &layers), 3_000_000);
    assert_eq!(tax_on(250_000_000, &layers), 31_500_000);
    assert_eq!(tax_on(500_000_000, &layers), 94_000_000);
    assert_eq!(tax_on(5_000_000_000, &layers), 1_444_000_000);
    assert_eq!(tax_on(6_000_000_000, &layers), 1_794_000_000);
}

/// A sequence that looks random and is the same every run.
fn steps(seed: u64, count: usize, top: i64) -> Vec<i64> {
    let mut state = seed;

    (0..count)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            i64::try_from(state >> 33).unwrap_or(0) % top
        })
        .collect()
}

#[test]
fn the_monthly_tax_never_falls_as_the_gross_grows() {
    for status in ["TK/0", "K/1", "K/3"] {
        let mut grosses = steps(7, 400, 2_000_000_000);
        grosses.extend([
            0,
            5_400_000,
            5_400_001,
            6_200_000,
            6_200_001,
            1_400_000_000,
            1_400_000_001,
        ]);
        grosses.sort_unstable();
        let taxes: Vec<i64> = grosses.iter().map(|gross| monthly(status, *gross)).collect();

        assert!(taxes.windows(2).all(|pair| pair[0] <= pair[1]), "{status}");
    }
}

#[test]
fn the_tables_have_no_gap_and_the_rate_rises_by_row() {
    let rates = rates();
    for (code, rows) in [("A", 44), ("B", 40), ("C", 41)] {
        let table = rates.table(RateKind::Ter, code).expect("table");

        assert_eq!(table.len(), rows, "{code}");
        assert_eq!(table[0].lower, 0);
        assert!(
            table
                .last()
                .is_some_and(|last| last.upper.is_none() && last.value == 3_400)
        );
        for pair in table.windows(2) {
            assert_eq!(pair[0].upper.map(|upper| upper + 1), Some(pair[1].lower), "{code}");
            assert!(pair[0].value < pair[1].value, "{code}");
        }
    }
}

#[test]
fn december_takes_what_the_year_owes_whatever_was_taken_before() {
    let layers: Vec<_> = rates().table(RateKind::TaxLayer, "-").expect("layers").to_vec();
    for (index, gross) in steps(11, 200, 40_000_000).into_iter().enumerate() {
        let withheld = steps(index as u64, 1, 5_000_000)[0];
        let before = Ytd {
            gross: gross * 11,
            pension: gross / 100 * 11,
            withheld,
        };
        let figured = december("K/1", gross, gross / 100, 12, before);
        let Method::Annual(annual) = &figured.method else {
            panic!("annual");
        };

        assert_eq!(withheld + figured.tax, annual.tax);
        assert_eq!(annual.tax, tax_on(annual.taxable, &layers));
    }
}

#[test]
fn the_wage_above_a_cap_is_figured_at_the_cap() {
    let none = HashSet::new();
    let found = contributions(&rates(), 20_000_000, 3, &none).expect("rates");
    let of = |kind| found.iter().find(|one| one.kind == kind).expect("kind");

    // BPJS Kesehatan: 1% and 4% of at most 12.000.000.
    assert_eq!(
        (of(ContributionKind::Health).base, of(ContributionKind::Health).employee),
        (12_000_000, 120_000)
    );
    assert_eq!(of(ContributionKind::Health).employer, 480_000);
    // Jaminan Pensiun: 1% and 2% of at most 11.086.300 from 1 March 2026.
    assert_eq!(of(ContributionKind::Jp).base, 11_086_300);
    assert_eq!(of(ContributionKind::Jp).employee, 110_863);
    assert_eq!(of(ContributionKind::Jp).employer, 221_726);
    // JHT has no cap: 2% and 3,7%.
    assert_eq!(of(ContributionKind::Jht).employee, 400_000);
    assert_eq!(of(ContributionKind::Jht).employer, 740_000);
    // JKK of class 3 is 0,89% and JKM 0,3%, both the employer's.
    assert_eq!(of(ContributionKind::Jkk).employer, 178_000);
    assert_eq!(of(ContributionKind::Jkm).employer, 60_000);
    assert_eq!(of(ContributionKind::Jkk).employee, 0);
}

#[test]
fn below_the_cap_the_wage_itself_is_the_base() {
    let found = contributions(&rates(), 5_000_000, 1, &HashSet::new()).expect("rates");

    assert!(found.iter().all(|one| one.base == 5_000_000));
    let health = found
        .iter()
        .find(|one| one.kind == ContributionKind::Health)
        .expect("health");
    assert_eq!((health.employee, health.employer), (50_000, 200_000));
}

#[test]
fn a_contribution_someone_is_left_out_of_is_not_figured() {
    let left_out = HashSet::from([ContributionKind::Health, ContributionKind::Jp]);
    let found = contributions(&rates(), 5_000_000, 1, &left_out).expect("rates");

    assert!(found.iter().all(|one| !left_out.contains(&one.kind)));
    assert_eq!(found.len(), 3);
}

#[test]
fn the_pension_cap_follows_the_day_and_is_missing_before_the_first_row() {
    let on = |day| RateSet::on(&defaults(), day);

    assert_eq!(
        on(date(2025, 6, 30)).plain(RateKind::JpCap, "-").expect("cap").value,
        10_547_400
    );
    assert_eq!(
        on(date(2026, 2, 28)).plain(RateKind::JpCap, "-").expect("cap").value,
        10_547_400
    );
    assert_eq!(
        on(date(2026, 3, 1)).plain(RateKind::JpCap, "-").expect("cap").value,
        11_086_300
    );
    assert!(on(date(2025, 2, 28)).plain(RateKind::JpCap, "-").is_err());
    assert!(contributions(&on(date(2025, 2, 28)), 5_000_000, 1, &HashSet::new()).is_err());
}

#[test]
fn a_newer_row_takes_over_on_its_day_and_the_older_one_stays() {
    let mut rows = defaults();
    let mut newer = rows
        .iter()
        .find(|row| row.kind == RateKind::Ptkp && row.code == "TK/0")
        .expect("ptkp")
        .clone();
    newer.effective_from = date(2027, 1, 1);
    newer.value = 60_000_000;
    rows.push(newer);

    let value = |day| {
        RateSet::on(&rows, day)
            .plain(RateKind::Ptkp, "TK/0")
            .expect("ptkp")
            .value
    };
    assert_eq!(value(date(2026, 12, 31)), 54_000_000);
    assert_eq!(value(date(2027, 1, 1)), 60_000_000);
}

#[test]
fn what_the_application_starts_with_is_complete_and_says_where_it_is_from() {
    let rows = defaults();

    assert!(rows.iter().all(|row| !row.source.is_empty() && !row.note.is_empty()));
    // Only the surcharge for a person with no NPWP or NIK is not checked, and its note says why.
    assert!(
        rows.iter()
            .all(|row| row.verified || row.kind == RateKind::NoTaxIdSurcharge)
    );
    assert!(
        rows.iter()
            .any(|row| row.kind == RateKind::NoTaxIdSurcharge && !row.verified && row.note.contains("konsultan"))
    );
    for status in PTKP_STATUSES {
        assert!(
            rows.iter().any(|row| row.kind == RateKind::Ptkp && row.code == status),
            "{status}"
        );
    }
    // The company's cost of fund is its own to say: there is no row to start with, so a loan is not valued.
    for kind in RateKind::ALL
        .into_iter()
        .filter(|kind| *kind != RateKind::LoanCostOfFund)
    {
        assert!(rows.iter().any(|row| row.kind == kind), "{}", kind.as_str());
    }
    assert!(!rows.iter().any(|row| row.kind == RateKind::LoanCostOfFund));
    assert_eq!(PTKP_STATUSES, crate::domains::employees::PTKP_STATUSES);
}

#[test]
fn holiday_allowance_follows_the_months_worked() {
    let holiday = date(2026, 3, 20);

    // Twelve months or more: a month's wage.
    assert_eq!(thr(6_000_000, date(2025, 3, 20), holiday), 6_000_000);
    assert_eq!(thr(6_000_000, date(2020, 1, 1), holiday), 6_000_000);
    // From one month to eleven: that many twelfths, to the nearest rupiah.
    assert_eq!(thr(6_000_000, date(2026, 1, 1), holiday), 1_000_000);
    assert_eq!(thr(1_000_000, date(2025, 10, 20), holiday), 416_667);
    assert_eq!(thr(6_000_000, date(2025, 3, 21), holiday), 5_500_000);
    // Less than a month: nothing.
    assert_eq!(thr(6_000_000, date(2026, 2, 21), holiday), 0);
    assert_eq!(thr(6_000_000, date(2026, 3, 10), holiday), 0);
    assert_eq!(thr(6_000_000, date(2026, 4, 1), holiday), 0);
}

#[test]
fn a_month_that_ends_on_the_last_day_of_the_month_counts_whole() {
    assert_eq!(completed_months(date(2026, 1, 31), date(2026, 2, 28)), 1);
    assert_eq!(completed_months(date(2026, 1, 15), date(2026, 2, 14)), 0);
    assert_eq!(completed_months(date(2025, 12, 31), date(2026, 12, 31)), 12);
}

fn worker(pay: i64, wage: i64) -> Worker {
    Worker {
        employee_id: 1,
        joined_on: Some(date(2020, 1, 1)),
        left_on: None,
        wage,
        pay,
        taxable_extra: 0,
        cash: pay,
        before: Ytd::default(),
        lent: Lent::default(),
    }
}

fn kept(status: &str) -> Kept {
    Kept {
        status: Some(status.to_owned()),
        ..Kept::default()
    }
}

fn november() -> Month {
    Month {
        year: 2026,
        number: 11,
        to: date(2026, 11, 30),
    }
}

#[test]
fn the_gross_of_a_month_has_the_employer_share_of_kesehatan_jkk_and_jkm_and_not_of_jht_and_jp() {
    // 10.000.000 earned; the employer pays 4% of it to Kesehatan, 0,24% to JKK of class 1 and 0,3% to JKM.
    let outcome = assess(
        &rates(),
        1,
        november(),
        &[],
        &worker(10_000_000, 10_000_000),
        &kept("TK/0"),
    );
    let tax = outcome.tax.expect("tax");

    assert_eq!(tax.gross, 10_000_000 + 400_000 + 24_000 + 30_000);
    // 10.454.000 is in the 2,5% row of category A.
    assert_eq!(tax.amount, 261_350);
    assert!(!tax.last);
    // The employee's JHT 2% and JP 1% are what is deducted as pension, in December.
    assert_eq!(tax.pension, 200_000 + 100_000);
}

#[test]
fn thr_counts_in_the_gross_of_its_month() {
    let events = [ThrEvent {
        id: 4,
        name: "Idul Fitri".to_owned(),
        holiday_on: date(2026, 11, 20),
        period: "2026-11".to_owned(),
        created_by_sub: "sub".to_owned(),
    }];
    let outcome = assess(
        &rates(),
        1,
        november(),
        &events,
        &worker(10_000_000, 10_000_000),
        &kept("TK/0"),
    );

    assert_eq!(outcome.thr(), 10_000_000);
    assert_eq!(outcome.tax.expect("tax").gross, 20_454_000);
}

#[test]
fn a_person_without_a_status_is_not_taxed_and_a_missing_rate_is_named() {
    let none = assess(
        &rates(),
        1,
        november(),
        &[],
        &worker(10_000_000, 10_000_000),
        &Kept::default(),
    );
    assert!(none.tax.is_none());
    assert!(!none.contributions.is_empty());

    let early = Month {
        year: 2025,
        number: 1,
        to: date(2025, 1, 31),
    };
    let missing = assess(
        &RateSet::on(&defaults(), early.to),
        1,
        early,
        &[],
        &worker(10_000_000, 10_000_000),
        &kept("TK/0"),
    );
    assert_eq!(missing.missing.len(), 1);
    assert_eq!(missing.missing[0].kind, RateKind::JpCap);
}

#[test]
fn the_company_paying_the_tax_changes_what_is_taken_from_the_pay_and_not_the_tax() {
    let borne = Kept {
        tax_borne: true,
        ..kept("TK/0")
    };
    let theirs = assess(
        &rates(),
        1,
        november(),
        &[],
        &worker(10_000_000, 10_000_000),
        &kept("TK/0"),
    );
    let ours = assess(&rates(), 1, november(), &[], &worker(10_000_000, 10_000_000), &borne);

    assert_eq!(theirs.tax, ours.tax);
    assert_eq!(theirs.effect(), ours.effect() - ours.tax.expect("tax").amount);
}

#[test]
fn a_person_who_stops_this_month_or_works_in_december_settles_the_year() {
    let mut leaving = worker(10_000_000, 10_000_000);
    leaving.left_on = Some(date(2026, 12, 1));
    let november_last = crate::domains::statutory::is_last(&leaving, november());
    let december = Month {
        year: 2026,
        number: 12,
        to: date(2026, 12, 31),
    };

    assert!(november_last);
    assert!(crate::domains::statutory::is_last(&worker(1, 1), december));
    assert!(!crate::domains::statutory::is_last(&worker(1, 1), november()));
}

// ---------------------------------------------------------------------------------------------
// Fase 10: partial years, PPh 26, the surcharge of those without NPWP or NIK, gross up, and loans.
// ---------------------------------------------------------------------------------------------

use crate::domains::statutory::{Blocked, Note, Rate, Residency, art26, gross_up, loan_benefit, surcharge};

/// The settlement of a year in which the person is a domestic taxpayer for `subject_months`.
fn partial_year(
    gross: i64,
    before: Ytd,
    pension: i64,
    months: u32,
    subject_months: u32,
) -> crate::domains::statutory::Pph21 {
    let input = Taxable {
        status: "TK/0",
        gross,
        pension,
        months,
        last: true,
        before,
        subject_months,
    };

    pph21(&rates(), &input).expect("rates")
}

#[test]
fn a_foreigner_who_settles_in_indonesia_is_taxed_as_pmk_168_tuan_c() {
    // Tuan C, TK/0, from 1 September 2024: 15.500.000 a month, zakat 775.000 a month, and in
    // September to November 1.085.000 (7%) a month by the monthly table.
    let before = Ytd {
        gross: 46_500_000,
        pension: 2_325_000,
        withheld: 3_255_000,
    };
    let figured = partial_year(15_500_000, before, 775_000, 4, 4);
    let Method::Annual(annual) = &figured.method else {
        panic!("a year is settled by the scale");
    };

    assert_eq!(annual.gross, 62_000_000);
    assert_eq!(annual.position_cost, 2_000_000);
    assert_eq!(annual.net, 56_900_000);
    assert_eq!(annual.annualized_net, 170_700_000);
    assert_eq!(annual.taxable, 116_700_000);
    assert_eq!(annual.full_tax, 11_505_000);
    assert_eq!(annual.tax, 3_835_000);
    assert_eq!(figured.tax, 580_000);
}

#[test]
fn a_foreigner_who_leaves_indonesia_is_taxed_as_pmk_168_tuan_e() {
    // Tuan E, TK/0, leaves on 1 September 2024: 17.500.000 a month for eight months, 1.400.000
    // (8%) taken for seven of them.
    let before = Ytd {
        gross: 122_500_000,
        pension: 0,
        withheld: 9_800_000,
    };
    let figured = partial_year(17_500_000, before, 0, 8, 8);
    let Method::Annual(annual) = &figured.method else {
        panic!("a year is settled by the scale");
    };

    assert_eq!(annual.gross, 140_000_000);
    assert_eq!(annual.position_cost, 4_000_000);
    assert_eq!(annual.net, 136_000_000);
    assert_eq!(annual.annualized_net, 204_000_000);
    assert_eq!(annual.taxable, 150_000_000);
    assert_eq!(annual.full_tax, 16_500_000);
    assert_eq!(annual.tax, 11_000_000);
    assert_eq!(figured.tax, 1_200_000);
}

#[test]
fn a_whole_year_is_not_annualized() {
    let before = Ytd {
        gross: 110_000_000,
        pension: 1_100_000,
        withheld: 2_200_000,
    };
    let figured = december("K/0", 10_000_000, 100_000, 12, before);
    let Method::Annual(annual) = &figured.method else {
        panic!("a year is settled by the scale");
    };

    assert_eq!(annual.subject_months, 12);
    assert_eq!(annual.annualized_net, annual.net);
    assert_eq!(annual.full_tax, annual.tax);
}

#[test]
fn the_working_of_a_partial_year_keeps_what_it_was_annualized_from() {
    let figured = partial_year(
        17_500_000,
        Ytd {
            gross: 122_500_000,
            pension: 0,
            withheld: 9_800_000,
        },
        0,
        8,
        8,
    );
    let input = Taxable {
        status: "TK/0",
        gross: 17_500_000,
        pension: 0,
        months: 8,
        last: true,
        before: Ytd::default(),
        subject_months: 8,
    };
    let working = figured.working(&input);

    assert_eq!(working["subject_months"], 8);
    assert_eq!(working["annualized_net"], 204_000_000);
    assert_eq!(working["full_tax"], 16_500_000);
}

#[test]
fn pph_26_is_a_fifth_of_the_whole_gross_as_pmk_168_tuan_x_and_tuan_y() {
    // Tuan X: 40.000.000 for work in Indonesia of less than 183 days.
    assert_eq!(art26(&rates(), 40_000_000).expect("rate").0, 8_000_000);
    // Tuan Y: US$2.500 at a rate of 15.000.
    assert_eq!(art26(&rates(), 2_500 * 15_000).expect("rate").0, 7_500_000);
    // Nothing is taken off, and nothing negative is taxed.
    assert_eq!(art26(&rates(), 0).expect("rate").0, 0);
    assert_eq!(art26(&rates(), -5).expect("rate").0, 0);
    // Before the regulation's day there is no rate.
    assert!(art26(&RateSet::on(&defaults(), date(2023, 12, 31)), 1).is_err());
}

#[test]
fn the_surcharge_is_a_fifth_of_the_tax_cut_to_the_rupiah_on_the_side_of_the_tax() {
    assert_eq!(surcharge(1_000_000, 2_000), 200_000);
    assert_eq!(surcharge(5, 2_000), 1);
    assert_eq!(surcharge(4, 2_000), 0);
    assert_eq!(surcharge(0, 2_000), 0);
    // A refund is cut the same way, so that a year's surcharges add up to the year's tax.
    assert_eq!(surcharge(-1_000_004, 2_000), -200_000);
    assert_eq!(surcharge(1_000_000, 0), 0);
}

fn tuan_g_tax(gross: i64) -> Result<i64, crate::domains::statutory::Missing> {
    let input = Taxable {
        status: "TK/0",
        gross,
        pension: 0,
        months: 1,
        last: false,
        before: Ytd::default(),
        subject_months: 12,
    };

    pph21(&rates(), &input).map(|figured| figured.tax)
}

#[test]
fn a_full_gross_up_is_the_tax_on_the_pay_with_the_allowance_in_it_as_pmk_168_tuan_g() {
    // Tuan G, TK/0, a salary of 51.827.997 and a tax the company pays: 65.605.059 of gross, 21%.
    let allowance = gross_up(51_827_997, tuan_g_tax).expect("rates").expect("settles");

    assert_eq!(allowance, 13_777_062);
    assert_eq!(51_827_997 + allowance, 65_605_059);
    assert_eq!(tuan_g_tax(65_605_059).expect("rates"), 13_777_062);
}

#[test]
fn a_tax_allowance_that_is_given_is_tax_on_the_gross_of_the_official_example_tuan_h() {
    // Tuan H, K/2: 6.500.000 and a tax allowance of 300.000 make 6.800.000, taxed at 0,5%.
    assert_eq!(monthly("K/2", 6_800_000), 34_000);
}

#[test]
fn a_gross_up_settles_on_an_allowance_that_is_its_own_tax_or_says_it_did_not() {
    for base in [
        0,
        4_000_000,
        5_399_999,
        6_200_000,
        10_000_000,
        25_000_000,
        51_827_997,
        120_000_000,
        700_000_000,
    ] {
        match gross_up(base, tuan_g_tax).expect("rates") {
            Some(allowance) => {
                assert_eq!(tuan_g_tax(base + allowance).expect("rates"), allowance, "{base}");
                // It does not depend on how often it is asked.
                assert_eq!(gross_up(base, tuan_g_tax).expect("rates"), Some(allowance));
            }
            None => {
                // Not settled: no allowance is its own tax, which is the case a step of the table makes.
                let one = tuan_g_tax(base).expect("rates");
                assert!(
                    (0..=one * 2 + 1_000_000).all(|a| tuan_g_tax(base + a).expect("rates") != a),
                    "{base}"
                );
            }
        }
    }
    // Nothing to tax: nothing to give.
    assert_eq!(gross_up(0, tuan_g_tax).expect("rates"), Some(0));
}

#[test]
fn a_gross_up_that_never_settles_is_not_guessed() {
    // A tax that is always one more than the allowance has no fixed point.
    assert_eq!(gross_up(1_000, |_| Ok(1)).expect("ok"), Some(1));
    let mut turn = 0;
    let swinging = gross_up(1_000, |_| {
        turn += 1;
        Ok(if turn % 2 == 1 { 5 } else { 9 })
    })
    .expect("ok");
    assert_eq!(swinging, None);
}

fn cost_of_fund(bps: i64) -> RateSet {
    RateSet::on(
        &[Rate {
            id: 1,
            kind: RateKind::LoanCostOfFund,
            code: "-".to_owned(),
            effective_from: date(2024, 1, 1),
            lower: 0,
            upper: None,
            value: bps,
            source: "Biaya dana perusahaan".to_owned(),
            verified: true,
            note: String::new(),
        }],
        date(2026, 12, 31),
    )
}

#[test]
fn a_loan_below_the_cost_of_fund_has_the_difference_as_benefit_as_in_the_dgt_memo() {
    // ND-14/PJ/PJ.02/2024 attachment: a loan of Rp1,2 billion over 60 months, the bank's cost of
    // fund 11% a year. Nona P pays 10%: 1.200.000.000 x 10% x 5/60 = 10.000.000 of interest in the
    // month; the bank's cost is 11.000.000; the benefit is 1.000.000.
    let benefit = loan_benefit(&cost_of_fund(1_100), 1_200_000_000, 10_000_000).expect("benefit");
    assert_eq!(
        (benefit.cost, benefit.paid, benefit.benefit),
        (11_000_000, 10_000_000, 1_000_000)
    );
    // Nyonya K pays 13%: more than the cost, so nothing.
    assert_eq!(loan_benefit(&cost_of_fund(1_100), 1_200_000_000, 13_000_000), None);
    // Equal: nothing.
    assert_eq!(loan_benefit(&cost_of_fund(1_100), 1_200_000_000, 11_000_000), None);
}

#[test]
fn a_loan_is_not_valued_without_the_companys_cost_of_fund() {
    assert_eq!(loan_benefit(&rates(), 1_200_000_000, 0), None);
    assert_eq!(loan_benefit(&cost_of_fund(1_100), 0, 0), None);
    // No principal, no benefit, whatever was paid.
    assert_eq!(loan_benefit(&cost_of_fund(1_100), -5, 0), None);
}

fn foreigner() -> Kept {
    Kept {
        status: Some("TK/0".to_owned()),
        residency: Residency::Foreign,
        ..Kept::default()
    }
}

#[test]
fn a_non_resident_pays_pph_26_on_what_is_paid_and_has_no_pph_21() {
    let outcome = assess(
        &rates(),
        1,
        november(),
        &[],
        &worker(40_000_000, 40_000_000),
        &foreigner(),
    );
    let tax = outcome.tax.expect("tax");

    assert!(tax.art26);
    assert_eq!(tax.gross, 40_000_000);
    assert_eq!(tax.amount, 8_000_000);
    assert_eq!(tax.working["method"], "art26");
    assert!(!tax.last);
    assert!(outcome.notes.contains(&Note::ForeignTax));
    assert!(outcome.missing.is_empty());
    // BPJS is figured as for anyone.
    assert!(!outcome.contributions.is_empty());
}

#[test]
fn a_non_resident_needs_no_ptkp_status() {
    let outcome = assess(
        &rates(),
        1,
        november(),
        &[],
        &worker(40_000_000, 40_000_000),
        &Kept {
            residency: Residency::Foreign,
            ..Kept::default()
        },
    );

    assert_eq!(outcome.tax.expect("tax").amount, 8_000_000);
}

#[test]
fn the_months_before_and_after_being_a_domestic_taxpayer_are_pph_26() {
    let mut person = kept("TK/0");
    person.domestic_from = Some(date(2026, 9, 1));
    person.domestic_until = Some(date(2026, 11, 30));
    let month = |number: u8, to| Month { year: 2026, number, to };
    let in_month = |month| assess(&rates(), 1, month, &[], &worker(15_500_000, 15_500_000), &person);

    assert!(in_month(month(8, date(2026, 8, 31))).tax.expect("tax").art26);
    let september = in_month(month(9, date(2026, 9, 30)));
    assert!(!september.tax.as_ref().expect("tax").art26);
    assert!(september.notes.contains(&Note::CreditNotFigured));
    // The month the person ceases to be one settles the year.
    let november = in_month(month(11, date(2026, 11, 30)));
    let tax = november.tax.expect("tax");
    assert!(tax.last);
    assert_eq!(tax.working["subject_months"], 3);
    assert!(in_month(month(12, date(2026, 12, 31))).tax.expect("tax").art26);
}

#[test]
fn a_person_without_npwp_or_nik_pays_a_fifth_more_as_its_own_line_of_the_tax() {
    let mut person = kept("TK/0");
    person.no_tax_id = true;
    let outcome = assess(&rates(), 1, november(), &[], &worker(10_000_000, 10_000_000), &person);
    let tax = outcome.tax.clone().expect("tax");

    // The tax is the one of anyone: 261.350 (see the gross of a month above), and a fifth of it more.
    assert_eq!(tax.amount, 261_350);
    assert_eq!(tax.surcharge, 52_270);
    assert_eq!(tax.surcharge_rate.as_ref().expect("row")["verified"], false);
    assert!(outcome.notes.contains(&Note::Surcharged));
    // What is taken from the pay is both.
    let bpjs = outcome.employee_bpjs();
    assert_eq!(outcome.effect(), -bpjs - 261_350 - 52_270);
    // With a number it is as before.
    let with_number = assess(
        &rates(),
        1,
        november(),
        &[],
        &worker(10_000_000, 10_000_000),
        &kept("TK/0"),
    );
    assert_eq!(with_number.tax.expect("tax").surcharge, 0);
}

#[test]
fn the_surcharge_is_off_when_a_row_gives_it_no_rate() {
    let mut person = kept("TK/0");
    person.no_tax_id = true;
    let rows: Vec<Rate> = defaults()
        .into_iter()
        .filter(|row| row.kind != RateKind::NoTaxIdSurcharge)
        .collect();
    let outcome = assess(
        &RateSet::on(&rows, date(2026, 12, 31)),
        1,
        november(),
        &[],
        &worker(10_000_000, 10_000_000),
        &person,
    );

    assert_eq!(outcome.tax.expect("tax").surcharge, 0);
    assert!(!outcome.notes.contains(&Note::Surcharged));
}

#[test]
fn a_gross_up_pays_the_tax_as_pay_so_that_the_net_is_the_same_and_leaves_bpjs_alone() {
    let mut person = kept("TK/0");
    person.tax_borne = true;
    person.gross_up = true;
    let plain = assess(
        &rates(),
        1,
        november(),
        &[],
        &worker(10_000_000, 10_000_000),
        &kept("TK/0"),
    );
    let grossed = assess(&rates(), 1, november(), &[], &worker(10_000_000, 10_000_000), &person);
    let tax = grossed.tax.clone().expect("tax");

    // The tax is on the pay with the allowance in it, and the allowance is that tax.
    assert!(grossed.allowance > 0);
    assert_eq!(grossed.allowance, tax.amount);
    assert_eq!(tax.gross, plain.tax.expect("tax").gross + grossed.allowance);
    assert_eq!(tax.working["gross_up"], true);
    assert_eq!(tax.working["allowance"], grossed.allowance);
    // BPJS is on the wage, and the allowance is not wage.
    assert_eq!(grossed.contributions, plain.contributions);
    // The employee takes home what they were paid, less BPJS.
    assert_eq!(grossed.effect(), -grossed.employee_bpjs());
}

#[test]
fn a_gross_up_of_someone_without_npwp_or_nik_is_not_figured() {
    let mut person = kept("TK/0");
    person.tax_borne = true;
    person.gross_up = true;
    person.no_tax_id = true;
    let outcome = assess(&rates(), 1, november(), &[], &worker(10_000_000, 10_000_000), &person);

    assert!(outcome.tax.is_none());
    assert_eq!(outcome.blocked, vec![Blocked::GrossUpWithoutTaxId]);
}

#[test]
fn a_gross_up_of_a_non_resident_is_not_figured() {
    let mut person = foreigner();
    person.tax_borne = true;
    person.gross_up = true;
    let outcome = assess(&rates(), 1, november(), &[], &worker(10_000_000, 10_000_000), &person);

    assert!(outcome.tax.is_none());
    assert_eq!(outcome.blocked, vec![Blocked::GrossUpForeign]);
}

#[test]
fn a_tax_borne_without_a_gross_up_says_it_is_not_counted_as_income() {
    let mut person = kept("TK/0");
    person.tax_borne = true;
    let outcome = assess(&rates(), 1, november(), &[], &worker(10_000_000, 10_000_000), &person);

    assert!(outcome.notes.contains(&Note::BorneNotIncome));
    // As before: the tax is taken and given back, so nothing changes in the pay.
    assert_eq!(outcome.effect(), -outcome.employee_bpjs());
}

#[test]
fn a_loan_below_cost_adds_its_benefit_to_the_gross_and_not_to_the_cash() {
    let rows: Vec<Rate> = defaults()
        .into_iter()
        .chain(cost_of_fund(1_100).rows().cloned())
        .collect();
    let mut staff = worker(10_000_000, 10_000_000);
    staff.lent = Lent {
        opening: 120_000_000,
        interest: 800_000,
    };
    let plain = assess(
        &rates(),
        1,
        november(),
        &[],
        &worker(10_000_000, 10_000_000),
        &kept("TK/0"),
    );
    let lent = assess(
        &RateSet::on(&rows, date(2026, 12, 31)),
        1,
        november(),
        &[],
        &staff,
        &kept("TK/0"),
    );
    let benefit = lent.loan_benefit.clone().expect("benefit");

    // 120.000.000 x 11% / 12 = 1.100.000, less 800.000 paid.
    assert_eq!(benefit.benefit, 300_000);
    assert_eq!(lent.tax.expect("tax").gross, plain.tax.expect("tax").gross + 300_000);
    // It is not paid: only the tax on it is taken, which is nothing but the table's step here.
    assert!(lent.notes.contains(&Note::LoanBenefit));
}
