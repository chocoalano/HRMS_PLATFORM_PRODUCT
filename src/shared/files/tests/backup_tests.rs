//! The second copy of the private files.

use std::path::PathBuf;

use laravel::storage::{self, Disk};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

use crate::shared::files::backup;
use crate::testing::backup_folder;
use crate::testing::fixtures::create;

/// A backup folder of its own, gone when the test ends.
struct Target {
    folder: PathBuf,
    disk: Disk,
}

impl Target {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("hrmstest_backup_{}", laravel::str::uuid()));
        let disk = backup::disk_at(&folder).unwrap();

        Self { folder, disk }
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn put(disk: &Disk, path: &str, contents: &str) {
    disk.put(path, contents.to_owned()).await.unwrap();
}

async fn text(disk: &Disk, path: &str) -> String {
    String::from_utf8(disk.get(path).await.unwrap().to_vec()).unwrap()
}

#[laravel::test(app = create)]
async fn only_what_is_new_is_copied(_app: Application) {
    let _fake = storage::fake("local").unwrap();
    let source = storage::disk("local").unwrap();
    let target = Target::new();
    put(&source, "tenants/satu/documents/a", "A").await;
    put(&source, "tenants/dua/selfies/b", "B").await;
    put(&source, "framework/cache/c", "C").await;

    let first = backup::mirror(&source, &target.disk, false).await.unwrap();
    let second = backup::mirror(&source, &target.disk, false).await.unwrap();

    assert_eq!((first.copied, second.copied), (2, 0));
    assert_eq!(text(&target.disk, "tenants/satu/documents/a").await, "A");
    assert!(target.disk.missing("framework/cache/c").await.unwrap());
}

#[laravel::test(app = create)]
async fn what_was_removed_is_kept_for_thirty_days(app: Application) {
    let _fake = storage::fake("local").unwrap();
    let source = storage::disk("local").unwrap();
    let target = Target::new();
    for name in ["a", "b", "c", "d", "e"] {
        put(&source, &format!("tenants/satu/selfies/{name}"), name).await;
    }
    backup::mirror(&source, &target.disk, false).await.unwrap();
    source.delete("tenants/satu/selfies/a").await.unwrap();

    let run = backup::mirror(&source, &target.disk, false).await.unwrap();

    assert_eq!(run.set_aside, 1);
    assert!(target.disk.missing("tenants/satu/selfies/a").await.unwrap());
    let removed = format!("removed/{}/tenants/satu/selfies/a", laravel::now().date());
    assert_eq!(text(&target.disk, &removed).await, "a");

    app.travel(31.days());
    backup::mirror(&source, &target.disk, false).await.unwrap();
    assert!(target.disk.missing(&removed).await.unwrap());
}

#[laravel::test(app = create)]
async fn a_source_that_lost_most_of_its_files_leaves_the_backup_alone(_app: Application) {
    let _fake = storage::fake("local").unwrap();
    let source = storage::disk("local").unwrap();
    let target = Target::new();
    put(&source, "tenants/satu/documents/a", "A").await;
    backup::mirror(&source, &target.disk, false).await.unwrap();
    source.delete("tenants/satu/documents/a").await.unwrap();

    let run = backup::mirror(&source, &target.disk, false).await.unwrap();

    assert!(run.held_back);
    assert_eq!(text(&target.disk, "tenants/satu/documents/a").await, "A");
}

#[laravel::test(app = create)]
async fn a_loss_someone_has_checked_is_set_aside(_app: Application) {
    let _fake = storage::fake("local").unwrap();
    let source = storage::disk("local").unwrap();
    let target = Target::new();
    put(&source, "tenants/satu/documents/a", "A").await;
    backup::mirror(&source, &target.disk, false).await.unwrap();
    source.delete("tenants/satu/documents/a").await.unwrap();

    let run = backup::mirror(&source, &target.disk, true).await.unwrap();

    assert!(!run.held_back);
    assert_eq!(run.set_aside, 1);
    assert!(target.disk.missing("tenants/satu/documents/a").await.unwrap());
}

#[laravel::test(app = create)]
async fn restoring_brings_back_what_is_missing_and_overwrites_nothing(_app: Application) {
    let _fake = storage::fake("local").unwrap();
    let source = storage::disk("local").unwrap();
    let target = Target::new();
    put(&source, "tenants/satu/documents/a", "A").await;
    put(&source, "tenants/satu/documents/b", "B").await;
    backup::mirror(&source, &target.disk, false).await.unwrap();
    source.delete("tenants/satu/documents/a").await.unwrap();
    put(&source, "tenants/satu/documents/b", "lebih baru").await;

    let restored = backup::restore(&target.disk, &source).await.unwrap();

    assert_eq!(restored, 1);
    assert_eq!(text(&source, "tenants/satu/documents/a").await, "A");
    assert_eq!(text(&source, "tenants/satu/documents/b").await, "lebih baru");
}

#[laravel::test(app = create)]
async fn the_commands_run(app: Application) {
    let _fake = storage::fake("local").unwrap();

    app.command("files:backup").await.assert_successful();
    app.command("files:backup --accept-missing").await.assert_successful();
    app.command("files:restore").await.assert_successful();
    let _ = std::fs::remove_dir_all(backup_folder());
}
