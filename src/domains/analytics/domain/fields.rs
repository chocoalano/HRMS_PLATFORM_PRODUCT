//! The fields a report may name, and how much of a person each gives away.

use super::dataset::FieldKind;
use super::metrics::Sensitivity;

/// How sensitive a field is. A report has no `restricted` class: identity numbers, bank accounts and
/// base pay are not a type a field can have here, so no list can offer one.
pub type Classification = Sensitivity;

/// A field a report may select, filter, group, aggregate and order by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub kind: FieldKind,
    pub class: Classification,
}

/// The most sensitive of the classes; a report with no field at all is the lowest.
pub fn highest(classes: impl IntoIterator<Item = Classification>) -> Classification {
    classes.into_iter().max().unwrap_or(Classification::Internal)
}
