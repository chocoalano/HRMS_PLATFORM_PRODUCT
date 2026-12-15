use serde_json::json;

use super::Snapshot;

/// The numbers that identify an employee to the state, an insurer and the bank. They are kept apart
/// from the record, so that nothing that lists, exports or announces employees has them. There is no
/// `Debug`, so that none ends up in a log.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct EmployeeIdentity {
    pub nik: Option<String>,
    pub npwp: Option<String>,
    pub bpjs_health: Option<String>,
    pub bpjs_employment: Option<String>,
    pub ptkp_status: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account: Option<String>,
    pub bank_holder: Option<String>,
}

impl EmployeeIdentity {
    /// Every number, for the audit trail to fingerprint.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot::new(json!({
            "nik": self.nik,
            "npwp": self.npwp,
            "bpjs_health": self.bpjs_health,
            "bpjs_employment": self.bpjs_employment,
            "ptkp_status": self.ptkp_status,
            "bank_name": self.bank_name,
            "bank_account": self.bank_account,
            "bank_holder": self.bank_holder,
        }))
    }

    /// The names of the fields whose value differs from `before`.
    pub fn changes(&self, before: &Self) -> Vec<&'static str> {
        [
            ("nik", before.nik != self.nik),
            ("npwp", before.npwp != self.npwp),
            ("bpjs_health", before.bpjs_health != self.bpjs_health),
            ("bpjs_employment", before.bpjs_employment != self.bpjs_employment),
            ("ptkp_status", before.ptkp_status != self.ptkp_status),
            ("bank_name", before.bank_name != self.bank_name),
            ("bank_account", before.bank_account != self.bank_account),
            ("bank_holder", before.bank_holder != self.bank_holder),
        ]
        .into_iter()
        .filter_map(|(name, changed)| changed.then_some(name))
        .collect()
    }

    /// As someone without the permission to see it in full reads it: the numbers keep only enough to
    /// tell one from another.
    pub fn masked(&self) -> Self {
        let hidden = |number: &Option<String>| number.as_deref().map(mask);

        Self {
            nik: hidden(&self.nik),
            npwp: hidden(&self.npwp),
            bpjs_health: hidden(&self.bpjs_health),
            bpjs_employment: hidden(&self.bpjs_employment),
            bank_account: hidden(&self.bank_account),
            ..self.clone()
        }
    }
}

/// `3201********0004`: the last four, and the first four of a number long enough to keep most hidden.
fn mask(number: &str) -> String {
    let length = number.chars().count();
    let (lead, tail) = match length {
        12.. => (4, 4),
        5.. => (0, 4),
        _ => (0, 0),
    };

    number
        .chars()
        .enumerate()
        .map(|(at, digit)| if at < lead || at >= length - tail { digit } else { '*' })
        .collect()
}
