//! What a company lends, to whom, and how it is taken back.

/// The tenant's terms. Without a saved row these hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// The most that may be lent, in months of the wage (basic plus fixed allowances).
    pub ceiling_months: u8,
    pub max_tenor: u8,
    /// How many advances one person may have open at once.
    pub max_open: u8,
    pub min_service_months: u8,
    /// The most of a period's pay that installments may take (PP 36/2021 article 65).
    pub deduction_percent: u8,
    /// The flat yearly interest in basis points (100 is 1%). Without it nothing is added.
    pub interest_bps_per_year: u16,
    /// The most `interest_bps_per_year` may be set to, so that a typo does not become a loan shark.
    pub max_interest_bps: u16,
}

/// Where the most interest may be set to stops, whatever a tenant says: 100% a year.
pub const INTEREST_BPS_CEILING: u16 = 10_000;

impl Default for Policy {
    fn default() -> Self {
        Self {
            ceiling_months: 3,
            max_tenor: 12,
            max_open: 1,
            min_service_months: 3,
            deduction_percent: 50,
            interest_bps_per_year: 0,
            max_interest_bps: 2400,
        }
    }
}
