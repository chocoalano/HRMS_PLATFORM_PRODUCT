//! What a use case is asked to do.

use laravel::time::civil::Date;

use crate::domains::leave::domain::{Days, Portion};

#[derive(Clone, Debug)]
pub struct Attachment {
    pub name: String,
    pub contents: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Asking {
    pub leave_type_id: u64,
    pub starts_on: Date,
    pub ends_on: Date,
    pub portion: Option<Portion>,
    pub reason: String,
    pub attachment: Option<Attachment>,
}

/// A collective day, as HR asks for it.
#[derive(Clone, Debug)]
pub struct Declaring {
    pub day: Date,
    pub name: String,
    pub leave_type_id: Option<u64>,
    pub working_ids: Vec<u64>,
}

/// Days given to, or with a minus sign taken from, some people.
#[derive(Clone, Debug)]
pub struct Granting {
    pub leave_type_id: u64,
    pub employee_ids: Vec<u64>,
    pub days: Days,
    pub note: Option<String>,
}
