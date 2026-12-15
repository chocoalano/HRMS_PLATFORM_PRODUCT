//! Names that are written to the database outlive the code that wrote them: moving a type must not
//! change them.

use crate::domains::employees::RevokeAccess;
use laravel::queue::Job;

/// Queued revocations are found by this name.
#[test]
fn moving_code_keeps_the_names_already_stored() {
    assert_eq!(<RevokeAccess as Job>::NAME, "app::jobs::RevokeAccess");
}
