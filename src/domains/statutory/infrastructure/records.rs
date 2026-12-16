//! The rows of the statutory tables. Only the repository reads and writes them.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::domains::statutory::domain::{ContributionKind, RateKind};

#[model]
pub struct StatutorySetting {
    pub id: u64,
    pub tenant_id: u64,
    pub enabled: bool,
    pub risk_class: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct StatutoryRate {
    pub id: u64,
    pub tenant_id: u64,
    pub kind: RateKind,
    pub code: String,
    pub effective_from: Date,
    pub lower: i64,
    pub upper: Option<i64>,
    pub value: i64,
    pub source: String,
    pub verified: bool,
    pub note: String,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct StatutoryProfile {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub tax_borne: bool,
    pub gross_up: bool,
    pub foreign_national: bool,
    pub tax_residency: String,
    pub domestic_from: Option<Date>,
    pub domestic_until: Option<Date>,
    pub updated_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct StatutoryExclusion {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub kind: ContributionKind,
    pub reason: String,
    pub recorded_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct ThrEvent {
    pub id: u64,
    pub tenant_id: u64,
    pub name: String,
    pub holiday_on: Date,
    pub period: String,
    pub created_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
