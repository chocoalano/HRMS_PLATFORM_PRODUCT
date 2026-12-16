//! What a use case is asked to do.

use laravel::time::civil::Date;

#[derive(Clone, Debug)]
pub struct Asking {
    pub principal: i64,
    pub tenor: u8,
    pub reason: String,
}

/// Money handed over.
#[derive(Clone, Debug)]
pub struct Disbursing {
    pub on: Date,
    pub reference: String,
}
