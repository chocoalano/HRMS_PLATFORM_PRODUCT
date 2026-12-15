//! What the company puts in an employee's hands.

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Laptop,
    Phone,
    Vehicle,
    AccessCard,
    Other,
}

/// Where a thing of the company's stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssetStatus {
    #[default]
    Available,
    /// With an employee: only a handover puts it there and only a return takes it out.
    Assigned,
    Maintenance,
    Lost,
}

/// What a thing is.
#[derive(Clone, Debug)]
pub struct AssetDetails {
    pub kind: AssetKind,
    pub name: String,
    pub serial: Option<String>,
}

/// One thing of the inventory, under its own code.
#[derive(Clone, Debug)]
pub struct CompanyAsset {
    pub id: u64,
    pub code: String,
    pub details: AssetDetails,
    pub status: AssetStatus,
}

/// Why an inventory write or a handover is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetRefusal {
    CodeTaken,
    SerialTaken,
    /// The thing named by its code is not available.
    CodeUnavailable,
    /// The thing with that serial number is not available.
    SerialUnavailable,
}

/// What is said when something is handed over. A code or serial number the inventory knows names
/// that thing; otherwise it is added, under a new code when none is given.
#[derive(Clone, Debug)]
pub struct Handover {
    pub code: Option<String>,
    pub kind: AssetKind,
    pub name: String,
    pub serial: Option<String>,
    pub condition: Option<String>,
    pub handed_over_on: Date,
}

/// One thing as it is kept. `returned_on` is `None` while the employee holds it.
#[derive(Clone, Debug)]
pub struct Asset {
    pub id: u64,
    pub company_asset_id: Option<u64>,
    pub handover: Handover,
    pub returned_on: Option<Date>,
    pub return_condition: Option<String>,
}

/// What is said when something comes back.
#[derive(Clone, Debug)]
pub struct Return {
    pub on: Date,
    pub condition: Option<String>,
    /// Where the thing stands from now.
    pub state: AssetStatus,
}
