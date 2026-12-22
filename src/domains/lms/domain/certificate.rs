//! What a person is given for completing a course. It keeps the name and title of that day.

use laravel::time::civil::Date;

#[derive(Clone, Debug)]
pub struct Certificate {
    pub id: u64,
    /// Unique and not to be guessed.
    pub serial: String,
    pub enrollment_id: u64,
    pub course_id: u64,
    pub version_id: u64,
    pub employee_id: u64,
    pub employee_name: String,
    pub employee_number: String,
    pub course_title: String,
    pub version_number: u32,
    /// The quiz score in percent; `None` for a course without a quiz.
    pub score: Option<u32>,
    pub issued_on: Date,
    /// The last day it holds; `None` when it does not run out.
    pub expires_on: Option<Date>,
    /// The day the course was assigned again because this one was running out.
    pub renewed_on: Option<Date>,
}

#[derive(Clone, Debug)]
pub struct NewCertificate {
    pub serial: String,
    pub enrollment_id: u64,
    pub course_id: u64,
    pub version_id: u64,
    pub employee_id: u64,
    pub employee_name: String,
    pub employee_number: String,
    pub course_title: String,
    pub version_number: u32,
    pub score: Option<u32>,
    pub issued_on: Date,
    pub expires_on: Option<Date>,
}
