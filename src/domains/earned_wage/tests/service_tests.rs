//! The use cases' own arithmetic, apart from the database.

use crate::domains::earned_wage::{Repayment, WithdrawalStatus};

#[test]
fn statuses_and_repayments_are_written_as_the_pages_and_the_export_read_them() {
    assert_eq!(WithdrawalStatus::Requested.as_str(), "requested");
    assert_eq!(WithdrawalStatus::Unknown.as_str(), "unknown");
    assert_eq!(Repayment::Carried.as_str(), "carried");
}

#[test]
fn only_what_is_still_to_be_taken_back_is_owed() {
    assert!(Repayment::Open.owes() && Repayment::Carried.owes() && Repayment::Failed.owes());
    assert!(!Repayment::Deducted.owes() && !Repayment::Waived.owes());
}
