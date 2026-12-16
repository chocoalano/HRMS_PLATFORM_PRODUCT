//! Why a rate, a setting or a status was not taken.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatutoryRefusal {
    UnknownEmployee,
    /// Not a status the tables know.
    BadStatus,
    /// Not a kind of rate, or a code it does not take.
    BadRate,
    /// The text of a table of rates could not be read, with the line that failed.
    BadTable(usize),
    /// A table whose rows leave a gap or overlap.
    BrokenTable,
    /// Rows of that kind, code and day exist already; they are never written over.
    RateExists,
    /// A rate without the regulation it comes from.
    NeedsSource,
    /// A risk class outside 1 to 5.
    BadRiskClass,
    /// Switched on before any rate was loaded.
    NoRates,
    /// A reason is needed to leave someone out.
    NeedsReason,
    BadKind,
    /// A month that is not `YYYY-MM`.
    BadPeriod,
    UnknownEvent,
    /// A tax residency that is neither domestic nor foreign.
    BadResidency,
    /// The day someone ceases to be a domestic taxpayer is before the day they became one, or the two
    /// are not in the same year.
    BadDomesticDates,
    /// A gross up needs the company to bear the tax.
    GrossUpNeedsBorne,
}
