//! The use cases' own arithmetic, apart from the database.

use crate::domains::cash_advance::request_cash_advance::rupiah;

#[test]
fn rupiah_are_grouped_by_thousands_with_dots() {
    assert_eq!(rupiah(0), "Rp 0");
    assert_eq!(rupiah(1_000), "Rp 1.000");
    assert_eq!(rupiah(30_000_000), "Rp 30.000.000");
    assert_eq!(rupiah(-1_500), "-Rp 1.500");
}
