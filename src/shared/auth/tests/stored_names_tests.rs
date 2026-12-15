//! Names that are written to the database outlive the code that wrote them.

use crate::shared::auth::User;
use laravel::model::Model;

/// Role assignments are found by the model type.
#[test]
fn moving_the_account_keeps_the_type_already_stored() {
    assert_eq!(<User as Model>::META.morph, "user");
}
