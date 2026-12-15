//! Files kept sealed on the private disk.

use laravel::storage;
use laravel::testing::prelude::*;

use crate::shared::files::vault;
use crate::testing::fixtures::create;

#[laravel::test(app = create)]
async fn what_is_kept_is_sealed_and_comes_back(_app: Application) {
    let disk = storage::fake("local").unwrap();

    let path = vault::put("tenants/satu/selfies", b"wajah rahasia").await.unwrap();

    assert!(path.starts_with("tenants/satu/selfies/"));
    disk.assert_exists(&path).await;
    let stored = storage::disk("local").unwrap().get(&path).await.unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("wajah"));
    assert_eq!(vault::get(&path).await.unwrap(), b"wajah rahasia");
}

#[laravel::test(app = create)]
async fn a_deleted_file_is_gone(_app: Application) {
    let disk = storage::fake("local").unwrap();
    let path = vault::put("tenants/satu/selfies", b"wajah").await.unwrap();

    vault::delete(&path).await.unwrap();

    disk.assert_missing(&path).await;
}
