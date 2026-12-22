//! Lesson files on the private disk, in the tenant's own folder. A video is neither held in memory
//! nor sealed: it is copied in chunks, and later read in the parts the player asks for.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use laravel::storage::{self, Bytes};
use laravel::str;
use laravel::stream::try_stream;
use laravel::task::spawn_blocking;
use zip::ZipArchive;

use crate::domains::lms::application::ports::Shelf;
use crate::domains::lms::domain::FileKind;
use crate::shared::tenancy::Tenant;

const CHUNK: usize = 64 * 1024;

/// The brands an MP4 file names itself by. QuickTime's own is not among them: browsers don't
/// promise to play it.
const MP4_BRANDS: [&[u8; 4]; 15] = [
    b"isom", b"iso2", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"M4V ", b"M4VH", b"M4VP", b"dash",
    b"mmp4", b"MSNV", b"av01",
];

const ODP: &str = "application/vnd.oasis.opendocument.presentation";

pub struct LessonShelf;

fn sniff(mut file: File) -> std::io::Result<Option<FileKind>> {
    let mut head = [0_u8; 12];
    let mut read = 0;
    while read < head.len() {
        let more = file.read(&mut head[read..])?;
        if more == 0 {
            break;
        }
        read += more;
    }
    let head = &head[..read];
    if head.starts_with(b"%PDF-") {
        return Ok(Some(FileKind::Pdf));
    }
    if head.len() == 12 && &head[4..8] == b"ftyp" && MP4_BRANDS.iter().any(|brand| head[8..] == brand[..]) {
        return Ok(Some(FileKind::Mp4));
    }
    if head.starts_with(b"PK\x03\x04") {
        file.seek(SeekFrom::Start(0))?;

        return Ok(presentation(file));
    }

    Ok(None)
}

/// Whether an entry of an OpenDocument archive is code. An office suite may write the lists of its
/// Basic libraries though they hold nothing.
fn is_macro(entry: &str) -> bool {
    let basic = entry.strip_prefix("Basic/").is_some_and(|rest| {
        let file = rest.rsplit('/').next().unwrap_or_default();
        !matches!(file, "" | "script-lc.xml" | "script-lb.xml")
    });

    basic || (entry.starts_with("Scripts/") && !entry.ends_with('/'))
}

/// Which presentation a zip archive is, if it is one. A presentation that carries macros is not
/// taken.
fn presentation(file: File) -> Option<FileKind> {
    let mut archive = ZipArchive::new(file).ok()?;
    if archive.index_for_name("ppt/presentation.xml").is_some() {
        return archive
            .index_for_name("ppt/vbaProject.bin")
            .is_none()
            .then_some(FileKind::Pptx);
    }
    let mut named = String::new();
    archive
        .by_name("mimetype")
        .ok()?
        .take(ODP.len() as u64 + 1)
        .read_to_string(&mut named)
        .ok()?;

    // A name that can't be read can't be cleared either.
    let plain = archive.file_names().all(|name| name.is_ok_and(|name| !is_macro(&name)));

    (named == ODP && plain).then_some(FileKind::Odp)
}

impl Shelf for LessonShelf {
    async fn inspect(&self, source: &Path) -> laravel::Result<Option<FileKind>> {
        let source = source.to_owned();

        Ok(spawn_blocking(move || sniff(File::open(source)?)).await??)
    }

    async fn keep(&self, tenant: &Tenant, source: &Path) -> laravel::Result<String> {
        let source = source.to_owned();
        let mut file = spawn_blocking(move || File::open(source)).await??;
        let chunks = try_stream! {
            loop {
                let (back, chunk) = spawn_blocking(move || {
                    let mut buffer = vec![0_u8; CHUNK];
                    let read = file.read(&mut buffer)?;
                    buffer.truncate(read);

                    Ok::<_, std::io::Error>((file, buffer))
                })
                .await??;
                file = back;
                if chunk.is_empty() {
                    break;
                }
                yield Bytes::from(chunk);
            }
        };
        let path = format!("tenants/{}/lms/{}", tenant.sso_tenant_id, str::uuid());
        storage::disk("local")?
            .write_stream::<_, laravel::Error>(&path, chunks)
            .await?;

        Ok(path)
    }

    async fn remove(&self, path: &str) -> laravel::Result<()> {
        storage::disk("local")?.delete(path).await?;

        Ok(())
    }
}
