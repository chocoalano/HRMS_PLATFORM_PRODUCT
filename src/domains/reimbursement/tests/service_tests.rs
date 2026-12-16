//! The use cases' own arithmetic, apart from the database.

use crate::domains::reimbursement::request_reimbursement::rupiah;

#[test]
fn rupiah_are_grouped_by_thousands_with_dots() {
    assert_eq!(rupiah(0), "Rp 0");
    assert_eq!(rupiah(999), "Rp 999");
    assert_eq!(rupiah(1_000), "Rp 1.000");
    assert_eq!(rupiah(1_250_000), "Rp 1.250.000");
}
