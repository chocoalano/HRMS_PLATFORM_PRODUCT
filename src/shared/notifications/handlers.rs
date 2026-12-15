//! A person's own notices: everyone signed in to the organization has a bell, and only theirs.

pub mod notifications {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use serde::Serialize;

    use crate::shared::auth::access::permission;
    use crate::shared::notifications::templates::{self, Template};
    use crate::shared::notifications::{self, InAppNotification, settings};
    use crate::shared::pagination::Paging;
    use crate::shared::tenancy::workspace::Workspace;

    const PER_PAGE: u64 = 20;

    #[laravel::input]
    #[validate(authenticated)]
    pub struct Acknowledge {
        #[validate(required)]
        pub tenant: String,
    }

    #[derive(Serialize)]
    struct NoticeView {
        id: u64,
        title: String,
        link: Option<String>,
        read: bool,
        /// Of a kind the company marks as important.
        important: bool,
        created_at: laravel::time::Timestamp,
    }

    impl NoticeView {
        fn new(notice: &InAppNotification, wording: &[Template]) -> Self {
            Self {
                id: notice.id,
                title: notice.title.clone(),
                link: notice.link.clone(),
                read: notice.read_at.is_some(),
                important: templates::important(wording, notice.link.as_deref()),
                created_at: notice.created_at,
            }
        }
    }

    pub async fn index(workspace: Workspace, Query(paging): Query<Paging>) -> laravel::Result<Page> {
        let page = paging.page.map(u64::from);
        let found = notifications::latest(&workspace.tenant, &workspace.user.sub, PER_PAGE, page).await?;

        let tenant = &workspace.tenant;
        let wording = templates::all(tenant).await?;
        let keeper = workspace.can(permission::NOTIFICATIONS_MANAGE).await? && !workspace.restricted;
        let company = match keeper {
            true => {
                let chosen = settings::company(tenant).await?;
                Some(serde_json::json!({
                    "kinds": chosen.kinds,
                    "closing": chosen.closing,
                    "failed": notifications::failed(tenant).await?,
                    "stats": notifications::stats(tenant).await?,
                    "templates": wording,
                }))
            }
            false => None,
        };

        Ok(inertia::render(
            "Notifications",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                notifications => found.map(|notice| NoticeView::new(&notice, &wording)),
                email => settings::wants_email(tenant, &workspace.user.sub).await?,
                company => company,
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<Acknowledge>,
    ) -> laravel::Result<Redirect> {
        workspace.confirm(&form.tenant)?;
        let done = notifications::read(&workspace.tenant, &workspace.user.sub, id).await?;
        laravel::abort_unless(done, 404)?;

        Ok(Redirect::back().status(303))
    }
}

pub mod notification_reads {
    use laravel::prelude::*;

    use super::notifications::Acknowledge;
    use crate::shared::notifications;
    use crate::shared::tenancy::workspace::Workspace;

    /// Marks everything waiting for the person as read.
    pub async fn store(workspace: Workspace, Valid(form): Valid<Acknowledge>) -> laravel::Result<Redirect> {
        workspace.confirm(&form.tenant)?;
        notifications::read_all(&workspace.tenant, &workspace.user.sub).await?;

        Ok(Redirect::back().status(303))
    }
}

pub mod notification_preferences {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::shared::notifications::settings;
    use crate::shared::tenancy::workspace::Workspace;

    #[laravel::input]
    #[validate(authenticated)]
    pub struct PreferenceForm {
        #[validate(required)]
        pub tenant: String,
        #[validate(required.message("Pilih nyala atau mati."), label = "Email")]
        pub email: bool,
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<PreferenceForm>) -> laravel::Result<Redirect> {
        workspace.confirm(&form.tenant)?;
        settings::choose_email(&workspace.tenant, &workspace.user.sub, form.email).await?;
        inertia::flash("toast", "Pilihan email disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod notification_settings {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::shared::auth::access::permission;
    use crate::shared::notifications::settings::{self, Company, KINDS};
    use crate::shared::tenancy::workspace::Workspace;

    #[laravel::input]
    #[validate(authenticated)]
    pub struct SettingsForm {
        #[validate(required)]
        pub tenant: String,
        /// Left out when nothing is to be emailed.
        #[serde(default)]
        pub kinds: Vec<String>,
        #[validate(max_length(500).message("Salam penutup paling banyak :max karakter."), label = "Salam penutup")]
        pub closing: Option<String>,
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<SettingsForm>) -> laravel::Result<Redirect> {
        workspace.confirm(&form.tenant)?;
        workspace
            .authorize_company_wide(permission::NOTIFICATIONS_MANAGE)
            .await?;
        if form.kinds.iter().any(|kind| !KINDS.contains(&kind.as_str())) {
            invalid!(kinds => "Jenis pemberitahuan tidak dikenal.");
        }
        let chosen = Company {
            kinds: form.kinds,
            closing: form.closing,
        };
        settings::save_company(&workspace.tenant, &workspace.user, &chosen).await?;
        inertia::flash("toast", "Pengaturan email disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod notification_templates {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::shared::auth::access::permission;
    use crate::shared::notifications::settings::KINDS;
    use crate::shared::notifications::templates::{self, Template};
    use crate::shared::tenancy::workspace::Workspace;

    #[laravel::input]
    #[validate(authenticated)]
    pub struct TemplateForm {
        #[validate(required)]
        pub tenant: String,
        /// Left out is no.
        pub important: Option<bool>,
        #[validate(max_length(200).message("Judul email paling banyak :max karakter."), label = "Judul email")]
        pub subject: Option<String>,
        #[validate(max_length(1000).message("Kalimat pembuka paling banyak :max karakter."), label = "Kalimat pembuka")]
        pub intro: Option<String>,
    }

    pub async fn update(
        workspace: Workspace,
        Params(kind): Params<String>,
        Valid(form): Valid<TemplateForm>,
    ) -> laravel::Result<Redirect> {
        workspace.confirm(&form.tenant)?;
        workspace
            .authorize_company_wide(permission::NOTIFICATIONS_MANAGE)
            .await?;
        if !KINDS.contains(&kind.as_str()) {
            invalid!(kind => "Jenis pemberitahuan tidak dikenal.");
        }
        let written = |words: Option<String>| words.filter(|words| !words.trim().is_empty());
        let template = Template {
            kind,
            important: form.important.unwrap_or_default(),
            subject: written(form.subject),
            intro: written(form.intro),
        };
        templates::save(&workspace.tenant, &workspace.user, &template).await?;
        inertia::flash("toast", "Templat pemberitahuan disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

/// Puts what was given up on back in line: one, or all of it.
pub mod notification_delivery_retries {
    use laravel::inertia;
    use laravel::prelude::*;

    use super::notifications::Acknowledge;
    use crate::shared::auth::access::permission;
    use crate::shared::notifications;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<Acknowledge>,
    ) -> laravel::Result<Redirect> {
        let retried = retry(&workspace, &form, Some(id)).await?;
        laravel::abort_unless(retried > 0, 404)?;

        Ok(Redirect::back().status(303))
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<Acknowledge>) -> laravel::Result<Redirect> {
        retry(&workspace, &form, None).await?;

        Ok(Redirect::back().status(303))
    }

    async fn retry(workspace: &Workspace, form: &Acknowledge, id: Option<u64>) -> laravel::Result<u64> {
        workspace.confirm(&form.tenant)?;
        workspace
            .authorize_company_wide(permission::NOTIFICATIONS_MANAGE)
            .await?;
        let retried = notifications::retry(&workspace.tenant, id).await?;
        inertia::flash("toast", "Email diantrekan lagi.")?;

        Ok(retried)
    }
}

pub mod api_notification_preferences {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use laravel::validation::ValidatesRequest;
    use serde_json::json;

    use crate::shared::errors::api_data;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::notifications::settings;
    use crate::shared::tenancy::workspace::Workspace;

    #[laravel::input]
    pub struct Choice {
        #[validate(required.message("Pilih nyala atau mati."), label = "Email")]
        pub email: bool,
    }

    /// The token was checked before this is reached, and a person chooses only for themselves.
    impl ValidatesRequest for Choice {
        async fn authorize(_: &Request) -> laravel::Result<bool> {
            Ok(true)
        }
    }

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        let email = settings::wants_email(&workspace.tenant, &workspace.user.sub).await?;

        Ok(api_data(json!({ "email": email })))
    }

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(choice): Valid<Choice>,
    ) -> laravel::Result<Response> {
        let (tenant, sub) = (&workspace.tenant, &workspace.user.sub);
        let asked = format!("PUT /notification-preferences {}", choice.email);

        guarded(tenant, sub, &headers, &asked, &[], async || {
            settings::choose_email(tenant, sub, choice.email).await?;

            Ok(done(200, json!({ "email": choice.email })))
        })
        .await
    }
}

pub mod api_notifications {
    use laravel::prelude::*;
    use serde_json::json;

    use crate::shared::errors::api_data;
    use crate::shared::notifications::templates::{self, Template};
    use crate::shared::notifications::{self, InAppNotification, opens};
    use crate::shared::pagination::Paging;
    use crate::shared::tenancy::workspace::Workspace;

    const PER_PAGE: u64 = 20;

    fn view(notice: &InAppNotification, wording: &[Template]) -> serde_json::Value {
        json!({
            "id": notice.id,
            "title": notice.title,
            "read": notice.read_at.is_some(),
            "opens": opens(&notice.key, notice.link.as_deref()),
            "important": templates::important(wording, notice.link.as_deref()),
            "created_at": notice.created_at,
        })
    }

    /// The latest first, with how many are unread.
    pub async fn index(workspace: Workspace, Query(paging): Query<Paging>) -> laravel::Result<Response> {
        let page = paging.page.map_or(1, u64::from).max(1);
        let (tenant, sub) = (&workspace.tenant, &workspace.user.sub);
        let found = notifications::latest(tenant, sub, PER_PAGE, Some(page)).await?;

        let wording = templates::all(tenant).await?;

        Ok(api_data(json!({
            "unread": notifications::unread(tenant, sub).await?,
            "next_page": found.has_more_pages().then_some(page + 1),
            "notifications": found.items().iter().map(|notice| view(notice, &wording)).collect::<Vec<_>>(),
        })))
    }
}

pub mod api_notification_reads {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::notifications;
    use crate::shared::tenancy::workspace::Workspace;

    /// Marks one as read.
    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
    ) -> laravel::Result<Response> {
        let asked = format!("PUT /notifications/{id}/read");
        let (tenant, sub) = (&workspace.tenant, &workspace.user.sub);

        guarded(tenant, sub, &headers, &asked, &[], async || {
            laravel::abort_unless(notifications::read(tenant, sub, id).await?, 404)?;

            Ok(done(200, json!({ "id": id })))
        })
        .await
    }

    /// Marks everything waiting for the person as read.
    pub async fn store(workspace: Workspace, headers: HeaderMap) -> laravel::Result<Response> {
        let (tenant, sub) = (&workspace.tenant, &workspace.user.sub);

        guarded(tenant, sub, &headers, "PUT /notification-reads", &[], async || {
            notifications::read_all(tenant, sub).await?;

            Ok(done(200, json!({})))
        })
        .await
    }
}
