//! The code a phone shows a kiosk, sealed with the application's key.

use laravel::crypt;
use laravel::time::Timestamp;

use crate::domains::attendance::application::ports::KioskCodes;
use crate::shared::tenancy::Tenant;

pub struct SealedCodes;

const PREFIX: &str = "hrk1.";

impl KioskCodes for SealedCodes {
    fn issue(&self, tenant: &Tenant, employee_id: u64, until: Timestamp) -> laravel::Result<String> {
        let sealed = crypt::encrypt_string(&format!("{}.{employee_id}.{}", tenant.id, until.as_second()))?;

        Ok(format!("{PREFIX}{sealed}"))
    }

    fn read(&self, tenant: &Tenant, code: &str, now: Timestamp) -> Option<u64> {
        let opened = crypt::decrypt_string(code.trim().strip_prefix(PREFIX)?).ok()?;
        let mut parts = opened.split('.');
        let (company, employee, until) = (parts.next()?, parts.next()?, parts.next()?);
        let kept = company.parse::<u64>().ok()? == tenant.id && until.parse::<i64>().ok()? >= now.as_second();

        kept.then(|| employee.parse().ok()).flatten()
    }
}
