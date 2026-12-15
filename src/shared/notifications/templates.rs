//! How a company words the email of each kind of notice, and which kinds it marks as important.
//! Every function works in the tenant in use.

use laravel::db;
use laravel::model::create;
use serde::Serialize;
use serde_json::json;

use super::record::NotificationTemplate;
use super::settings::{KINDS, kind_of};
use crate::shared::audit;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

/// The words left out mean the notice as it comes.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Template {
    pub kind: String,
    pub important: bool,
    pub subject: Option<String>,
    pub intro: Option<String>,
}

/// One for every kind, in the order of [`KINDS`].
pub async fn all(tenant: &Tenant) -> laravel::Result<Vec<Template>> {
    let kept = NotificationTemplate::query()
        .filter(NotificationTemplate::tenant_id.eq(tenant.id))
        .get()
        .await?;

    Ok(KINDS
        .iter()
        .map(|&kind| {
            kept.iter().find(|row| row.kind == kind).map_or_else(
                || Template {
                    kind: kind.to_owned(),
                    ..Template::default()
                },
                |row| Template {
                    kind: row.kind.clone(),
                    important: row.important,
                    subject: row.subject.clone(),
                    intro: row.intro.clone(),
                },
            )
        })
        .collect())
}

/// Keeps the wording of one kind, with who wrote it in the trail.
pub async fn save(tenant: &Tenant, actor: &User, template: &Template) -> laravel::Result<()> {
    db::transaction(async |_| {
        NotificationTemplate::query()
            .filter(NotificationTemplate::tenant_id.eq(tenant.id) & NotificationTemplate::kind.eq(&*template.kind))
            .delete()
            .await?;
        create!(NotificationTemplate {
            tenant_id: tenant.id,
            kind: template.kind.clone(),
            important: template.important,
            subject: template.subject.clone(),
            intro: template.intro.clone(),
        })
        .await?;

        audit::record(
            tenant,
            Some(actor),
            "notifications.template_saved",
            &format!("notification_template:{}", template.kind),
            json!({ "important": template.important }),
        )
        .await
    })
    .await
}

/// Whether a notice that leads here is of a kind marked as important.
pub fn important(wording: &[Template], link: Option<&str>) -> bool {
    let kind = kind_of(link);

    wording.iter().any(|one| one.kind == kind && one.important)
}

/// The words with `{judul}`, `{nama}` and `{perusahaan}` put in. What the notice says goes in last,
/// so that braces in it stay as they are.
pub fn filled(words: &str, title: &str, name: &str, company: &str) -> String {
    words
        .replace("{perusahaan}", company)
        .replace("{nama}", name)
        .replace("{judul}", title)
}
