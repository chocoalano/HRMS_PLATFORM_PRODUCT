//! What a person asked to have changed on their own record, which someone else decides.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use super::{Employee, EmployeeDetails, EmployeeIdentity};

/// Only what is named is to change. There is no `Debug`, so that no number ends up in a log.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileChange {
    pub full_name: Option<String>,
    pub birth_date: Option<Date>,
    pub gender: Option<String>,
    pub nik: Option<String>,
    pub npwp: Option<String>,
    pub bpjs_health: Option<String>,
    pub bpjs_employment: Option<String>,
    pub ptkp_status: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account: Option<String>,
    pub bank_holder: Option<String>,
}

impl ProfileChange {
    /// What is asked for, by field.
    pub fn values(&self) -> Vec<(&'static str, String)> {
        [
            ("full_name", self.full_name.clone()),
            ("birth_date", self.birth_date.map(|day| day.to_string())),
            ("gender", self.gender.clone()),
            ("nik", self.nik.clone()),
            ("npwp", self.npwp.clone()),
            ("bpjs_health", self.bpjs_health.clone()),
            ("bpjs_employment", self.bpjs_employment.clone()),
            ("ptkp_status", self.ptkp_status.clone()),
            ("bank_name", self.bank_name.clone()),
            ("bank_account", self.bank_account.clone()),
            ("bank_holder", self.bank_holder.clone()),
        ]
        .into_iter()
        .filter_map(|(field, value)| value.map(|value| (field, value)))
        .collect()
    }

    /// As it is shown where the numbers need not be read in full.
    pub fn masked(&self) -> Self {
        let hidden = EmployeeIdentity {
            nik: self.nik.clone(),
            npwp: self.npwp.clone(),
            bpjs_health: self.bpjs_health.clone(),
            bpjs_employment: self.bpjs_employment.clone(),
            bank_account: self.bank_account.clone(),
            ..EmployeeIdentity::default()
        }
        .masked();

        Self {
            nik: hidden.nik,
            npwp: hidden.npwp,
            bpjs_health: hidden.bpjs_health,
            bpjs_employment: hidden.bpjs_employment,
            bank_account: hidden.bank_account,
            ..self.clone()
        }
    }

    pub fn fields(&self) -> Vec<&'static str> {
        self.values().into_iter().map(|(field, _)| field).collect()
    }

    /// Who someone is, and where their pay goes, takes a paper to show for it.
    pub fn needs_proof(&self) -> bool {
        self.fields().iter().any(|field| {
            matches!(
                *field,
                "full_name" | "nik" | "npwp" | "ptkp_status" | "bank_name" | "bank_account" | "bank_holder"
            )
        })
    }

    /// Without what the record already says.
    pub fn differing(mut self, employee: &Employee, identity: &EmployeeIdentity) -> Self {
        fn keep<T: PartialEq>(asked: &mut Option<T>, held: Option<&T>) {
            if asked.as_ref() == held {
                *asked = None;
            }
        }
        keep(&mut self.full_name, Some(&employee.full_name));
        keep(&mut self.birth_date, employee.birth_date.as_ref());
        keep(&mut self.gender, employee.gender.as_ref());
        keep(&mut self.nik, identity.nik.as_ref());
        keep(&mut self.npwp, identity.npwp.as_ref());
        keep(&mut self.bpjs_health, identity.bpjs_health.as_ref());
        keep(&mut self.bpjs_employment, identity.bpjs_employment.as_ref());
        keep(&mut self.ptkp_status, identity.ptkp_status.as_ref());
        keep(&mut self.bank_name, identity.bank_name.as_ref());
        keep(&mut self.bank_account, identity.bank_account.as_ref());
        keep(&mut self.bank_holder, identity.bank_holder.as_ref());

        self
    }

    /// The record as it would then read; `None` when nothing of it changes.
    pub fn onto_details(&self, employee: &Employee) -> Option<EmployeeDetails> {
        if self.full_name.is_none() && self.birth_date.is_none() && self.gender.is_none() {
            return None;
        }
        let mut details = EmployeeDetails::from(employee);
        if let Some(name) = &self.full_name {
            details.full_name = name.clone();
        }
        details.birth_date = self.birth_date.or(details.birth_date);
        details.gender = self.gender.clone().or(details.gender);

        Some(details)
    }

    /// The numbers as they would then read; `None` when none of them changes.
    pub fn onto_identity(&self, held: &EmployeeIdentity) -> Option<EmployeeIdentity> {
        let asked = |new: &Option<String>, old: &Option<String>| new.clone().or_else(|| old.clone());
        let identity = EmployeeIdentity {
            nik: asked(&self.nik, &held.nik),
            npwp: asked(&self.npwp, &held.npwp),
            bpjs_health: asked(&self.bpjs_health, &held.bpjs_health),
            bpjs_employment: asked(&self.bpjs_employment, &held.bpjs_employment),
            ptkp_status: asked(&self.ptkp_status, &held.ptkp_status),
            bank_name: asked(&self.bank_name, &held.bank_name),
            bank_account: asked(&self.bank_account, &held.bank_account),
            bank_holder: asked(&self.bank_holder, &held.bank_holder),
        };

        (!identity.changes(held).is_empty()).then_some(identity)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProfileRequestState {
    Pending,
    Approved,
    Rejected,
    Cancelled,
}

/// The paper that backs a request, sealed on disk.
#[derive(Clone)]
pub struct Evidence {
    pub path: String,
    pub name: String,
    pub mime: String,
}

#[derive(Clone)]
pub struct ProfileRequest {
    pub id: u64,
    pub employee_id: u64,
    pub requested_by_sub: String,
    pub change: ProfileChange,
    pub evidence: Option<Evidence>,
    pub state: ProfileRequestState,
    /// Why it was turned down.
    pub note: Option<String>,
    pub decided_by_sub: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

/// Why something was not done with a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileRefusal {
    NothingChanged,
    ProofRequired,
    /// One is already waiting for this person.
    AlreadyWaiting,
    NotFound,
    NotPending,
    OwnRequest,
    /// Whoever it is about has left, or their account may not sign in.
    Departed,
    ReasonRequired,
    NikTaken,
}
