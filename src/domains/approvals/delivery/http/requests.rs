//! What the approvals pages send.

use laravel::prelude::*;
use laravel::validation::ValidatesRequest;

use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

#[laravel::input]
pub struct RuleForm {
    #[validate(required.message("Pilih jenis pengajuan."), label = "Jenis")]
    pub subject: String,
    #[validate(required.message("Pilih jumlah tingkat."), label = "Tingkat")]
    pub levels: u8,
    /// Asked after the managers; left out is no.
    pub department_head: Option<bool>,
    pub hr: Option<bool>,
    pub finance: Option<bool>,
    /// Hours each turn may take; left out for no limit.
    #[validate(invalid = "Batas waktu harus berupa angka jam.", label = "Batas waktu")]
    pub hours: Option<u16>,
    #[validate(one_of("escalate", "approve").message("Pilihan saat lewat batas tidak dikenal."), label = "Saat lewat batas")]
    pub on_overdue: Option<String>,
}

impl ValidatesRequest for RuleForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        // Which of the two it takes depends on the subject, which the handler checks.
        Ok(request.extension::<Workspace>().is_some() && Workspace::allows(request, permission::SELF_VIEW).await?)
    }
}

/// How long one of the other queues may wait.
#[laravel::input]
pub struct LimitForm {
    #[validate(required.message("Pilih jenis antrean."), label = "Antrean")]
    pub queue: String,
    /// Left out for no limit.
    #[validate(invalid = "Batas waktu harus berupa angka jam.", label = "Batas waktu")]
    pub hours: Option<u16>,
}

impl ValidatesRequest for LimitForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        // Which permission it takes depends on the queue, which the handler checks.
        Ok(request.extension::<Workspace>().is_some() && Workspace::allows(request, permission::SELF_VIEW).await?)
    }
}
