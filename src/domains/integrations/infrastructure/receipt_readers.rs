//! Receipt readers: the sandbox, which answers by itself, and `http_v1`, a service of the company's
//! own that is called on the contract in the task's README, signed and with the file in the body.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::domains::integrations::application::ports::ReceiptReader;
use crate::domains::integrations::domain::receipt::{READ_EVENT, READER_CONTRACT, digest, parse_reading};
use crate::domains::integrations::domain::{
    ReaderProvider, ReaderTarget, Reading, ReceiptFile, SandboxReading, Signed, Unread,
};
use crate::domains::integrations::infrastructure::signed_http::SignedHttp;
use crate::shared::events::correlation_id;
use crate::shared::tenancy;

pub struct ReceiptReaders {
    pub strict: bool,
}

/// What the sandbox "reads": a total that follows from the file, so that the same receipt reads the
/// same way each time, a merchant that says it is a sandbox, and today.
fn sandbox(mode: SandboxReading, file: &ReceiptFile<'_>) -> Result<Reading, Unread> {
    match mode {
        SandboxReading::Failed => Err(Unread::Failed),
        SandboxReading::Empty => Ok(Reading::default()),
        SandboxReading::Read => {
            let hash = Sha256::digest(file.contents);
            let seed = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]);

            Ok(Reading {
                merchant: Some("Toko Contoh (sandbox)".to_owned()),
                date: Some(tenancy::today()),
                total: Some(10_000 + i64::from(seed % 490) * 1_000),
                confidence_bps: Some(9_000),
            })
        }
    }
}

impl ReceiptReader for ReceiptReaders {
    async fn read(&self, target: &ReaderTarget, file: &ReceiptFile<'_>) -> Result<Reading, Unread> {
        if target.provider == ReaderProvider::Sandbox {
            return sandbox(target.sandbox, file);
        }
        let (Some(url), Some(secret)) = (&target.url, &target.secret) else {
            return Err(Unread::Failed);
        };
        let hash = digest(file.contents);
        // Only the kind of file is told: its name is the employee's own and says nothing the reader
        // needs.
        let extension = match file.mime() {
            "application/pdf" => "pdf",
            "image/png" => "png",
            _ => "jpg",
        };
        let body = json!({
            "contract": READER_CONTRACT,
            "file": {
                "name": format!("receipt.{extension}"),
                "mime": file.mime(),
                "size": file.contents.len(),
                "sha256": hash,
                "content_base64": STANDARD.encode(file.contents),
            },
        })
        .to_string();
        let key = format!("receipt:{hash}");
        let correlation = correlation_id();
        let sent = SignedHttp { strict: self.strict }
            .post(&Signed {
                url,
                secret,
                event: READ_EVENT,
                key: &key,
                body: &body,
                correlation_id: Some(&correlation),
            })
            .await;

        match sent {
            Ok(answer) if answer.successful() => parse_reading(&answer.body).ok_or(Unread::Failed),
            _ => Err(Unread::Failed),
        }
    }
}
