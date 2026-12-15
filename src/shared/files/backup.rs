//! A second copy of the private files. They are sealed already and never rewritten, so a copy is a
//! mirror that only takes what is new.

use std::path::Path;

use futures_util::TryStreamExt;
use laravel::config::Section;
use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};
use laravel::storage::{self, Disk};
use laravel::time::ToSpan;
use laravel::time::civil::Date;

/// Where the files that tenants uploaded live on the private disk.
const FOLDER: &str = "tenants";
/// What disappeared from the source waits here, by the day it was noticed.
const REMOVED: &str = "removed";
const KEPT_DAYS: i64 = 30;
/// More than this many missing at once, and more than a quarter, is a lost disk rather than a purge.
const ORDINARY_LOSS: usize = 20;

#[derive(Clone, Section)]
pub struct Backup {
    /// Best on another volume than the files themselves.
    #[env("HRMS_FILES_BACKUP_PATH", default = "storage/backups/files")]
    pub path: String,
}

/// What one run did.
#[derive(Debug, Default)]
pub struct Mirrored {
    pub copied: usize,
    pub set_aside: usize,
    /// So much was missing that nothing was set aside; someone should look.
    pub held_back: bool,
}

pub fn disk_at(folder: impl AsRef<Path>) -> laravel::Result<Disk> {
    let config = laravel::config::filesystems::LocalDisk::new(folder.as_ref());

    storage::manager().build(config)
}

/// `accept_missing` says someone has checked that what is gone was meant to go.
pub async fn mirror(source: &Disk, target: &Disk, accept_missing: bool) -> laravel::Result<Mirrored> {
    let mut run = Mirrored::default();
    let held: Vec<String> = source.all_files(FOLDER).try_collect().await?;
    for path in &held {
        if target.missing(path).await? {
            source.copy_to_disk(target, path).await?;
            run.copied += 1;
        }
    }

    let held: std::collections::HashSet<&str> = held.iter().map(String::as_str).collect();
    let kept: Vec<String> = target.all_files(FOLDER).try_collect().await?;
    let gone: Vec<&String> = kept.iter().filter(|path| !held.contains(path.as_str())).collect();
    run.held_back = !accept_missing
        && !gone.is_empty()
        && (held.is_empty() || (gone.len() > ORDINARY_LOSS && gone.len() * 4 > kept.len()));
    let today = laravel::now().date();
    if !run.held_back {
        for path in gone {
            target.move_to(path, &format!("{REMOVED}/{today}/{path}")).await?;
            run.set_aside += 1;
        }
    }

    let oldest = today.checked_sub(KEPT_DAYS.days())?;
    let days: Vec<String> = target.directories(REMOVED).try_collect().await?;
    for folder in days {
        let day = folder.rsplit('/').next().and_then(|name| name.parse::<Date>().ok());
        if day.is_some_and(|day| day < oldest) {
            target.delete_directory(&folder).await?;
        }
    }

    Ok(run)
}

/// Puts back what the source no longer has, and overwrites nothing.
pub async fn restore(target: &Disk, source: &Disk) -> laravel::Result<usize> {
    let kept: Vec<String> = target.all_files(FOLDER).try_collect().await?;
    let mut restored = 0;
    for path in kept {
        if source.missing(&path).await? {
            target.copy_to_disk(source, &path).await?;
            restored += 1;
        }
    }

    Ok(restored)
}

fn target() -> laravel::Result<Disk> {
    disk_at(&laravel::config().section::<Backup>().path)
}

/// Copies new private files to the backup folder. Fails when so much is missing that it held back.
#[command("files:backup")]
async fn back_up(
    /// Sets aside what is missing however much it is, after a large purge for instance.
    #[arg(long)]
    accept_missing: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let run = mirror(&storage::disk("local")?, &target()?, accept_missing).await?;
    console.line(format!("{} disalin, {} disisihkan.", run.copied, run.set_aside));
    if run.held_back {
        console.error(
            "Banyak berkas hilang dari sumbernya; cadangan dibiarkan. Periksa disk, lalu files:restore. Bila memang dihapus, jalankan files:backup --accept-missing.",
        );
    }

    Ok(u8::from(run.held_back))
}

/// Brings back the private files that are missing, from the backup folder.
#[command("files:restore")]
async fn restore_now(console: &mut Console) -> laravel::Result<()> {
    let restored = restore(&target()?, &storage::disk("local")?).await?;
    console.line(format!("{restored} berkas dipulihkan."));

    Ok(())
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // 01:30 in Jakarta.
    schedule.command("files:backup").daily_at("18:30");
}
