//! What the statutory pages show.

use std::collections::HashMap;

use laravel::time::civil::Date;
use serde::Serialize;

use crate::domains::reimbursement::request_reimbursement::rupiah;
use crate::domains::statutory::manage_employees::EmployeeRow;
use crate::domains::statutory::{Rate, RateKind, ThrEvent};

/// A percentage given in basis points, as people write it.
fn percent(bps: i64) -> String {
    match (bps / 100, bps % 100) {
        (whole, 0) => format!("{whole}%"),
        (whole, fraction) if fraction % 10 == 0 => format!("{whole},{}%", fraction / 10),
        (whole, fraction) => format!("{whole},{fraction:02}%"),
    }
}

fn value_text(kind: RateKind, value: i64) -> String {
    if kind.is_percent() {
        percent(value)
    } else {
        rupiah(value)
    }
}

/// The rows of one kind and code that start on one day, as one line of the page.
#[derive(Serialize)]
pub struct RateGroupView {
    pub kind: &'static str,
    pub code: String,
    pub effective_from: String,
    pub rows: usize,
    pub value: String,
    pub source: String,
    pub verified: bool,
    pub note: String,
    /// The group the calculation uses today.
    pub in_force: bool,
}

/// The rows grouped by what they set and the day they start, the newest day first.
pub fn groups(rows: &[Rate], today: Date) -> Vec<RateGroupView> {
    let mut order: Vec<(RateKind, String, Date)> = Vec::new();
    let mut held: HashMap<(RateKind, String, Date), Vec<&Rate>> = HashMap::new();
    for row in rows {
        let key = (row.kind, row.code.clone(), row.effective_from);
        held.entry(key.clone())
            .or_insert_with(|| {
                order.push(key);
                Vec::new()
            })
            .push(row);
    }
    let mut current: HashMap<(RateKind, String), Date> = HashMap::new();
    for (kind, code, from) in &order {
        if *from <= today {
            let latest = current.entry((*kind, code.clone())).or_insert(*from);
            *latest = (*latest).max(*from);
        }
    }
    order.sort_by(|one, other| (other.2, one.0, &one.1).cmp(&(one.2, other.0, &other.1)));

    order
        .into_iter()
        .filter_map(|key| {
            let theirs = held.get(&key)?;
            let first = theirs.first()?;
            let value = if theirs.len() > 1 || first.kind.is_table() {
                let top = theirs.iter().map(|row| row.value).max().unwrap_or(0);
                let low = theirs.iter().map(|row| row.value).min().unwrap_or(0);
                format!("{} baris, {} sampai {}", theirs.len(), percent(low), percent(top))
            } else {
                value_text(first.kind, first.value)
            };

            Some(RateGroupView {
                kind: first.kind.as_str(),
                code: first.code.clone(),
                effective_from: first.effective_from.to_string(),
                rows: theirs.len(),
                value,
                source: first.source.clone(),
                verified: theirs.iter().all(|row| row.verified),
                note: first.note.clone(),
                in_force: current.get(&(key.0, key.1.clone())) == Some(&key.2),
            })
        })
        .collect()
}

#[derive(Serialize)]
pub struct LeftOutView {
    pub kind: &'static str,
    pub reason: String,
}

/// One employee as the page shows them.
#[derive(Serialize)]
pub struct EmployeeView {
    pub id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub status: Option<String>,
    pub has_nik: bool,
    pub has_npwp: bool,
    pub tax_borne: bool,
    pub gross_up: bool,
    pub foreign_national: bool,
    pub residency: &'static str,
    pub domestic_from: Option<String>,
    pub domestic_until: Option<String>,
    pub left_out: Vec<LeftOutView>,
}

impl From<EmployeeRow> for EmployeeView {
    fn from(row: EmployeeRow) -> Self {
        Self {
            id: row.person.id,
            number: row.person.number,
            name: row.person.name,
            department: row.person.department,
            status: row.taxpayer.status,
            has_nik: row.taxpayer.has_nik,
            has_npwp: row.taxpayer.has_npwp,
            tax_borne: row.profile.tax_borne,
            gross_up: row.profile.gross_up,
            foreign_national: row.profile.foreign_national,
            residency: row.profile.residency.as_str(),
            domestic_from: row.profile.domestic_from.map(|day| day.to_string()),
            domestic_until: row.profile.domestic_until.map(|day| day.to_string()),
            left_out: row
                .left_out
                .into_iter()
                .map(|(kind, reason)| LeftOutView {
                    kind: kind.as_str(),
                    reason,
                })
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct HolidayView {
    pub id: u64,
    pub name: String,
    pub holiday_on: String,
    pub period: String,
}

impl From<&ThrEvent> for HolidayView {
    fn from(event: &ThrEvent) -> Self {
        Self {
            id: event.id,
            name: event.name.clone(),
            holiday_on: event.holiday_on.to_string(),
            period: event.period.clone(),
        }
    }
}
