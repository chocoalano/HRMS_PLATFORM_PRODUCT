//! What a use case is asked to do.

use laravel::time::civil::Date;

#[derive(Clone, Debug)]
pub struct Asking {
    pub work_date: Date,
    pub start_minute: u16,
    pub end_minute: u16,
    pub reason: String,
}
