//! The accounting endpoint, and the queue of what was sent to it.

use laravel::validation::invalid;

use crate::domains::integrations::{IntegrationRefusal, UrlRefusal};

fn refuse(refusal: IntegrationRefusal) -> laravel::Result<()> {
    match refusal {
        IntegrationRefusal::BadUrl(UrlRefusal::Malformed) => invalid!(url => "Alamat tidak valid."),
        IntegrationRefusal::BadUrl(UrlRefusal::Scheme) => {
            invalid!(url => "Pakai alamat https. HTTP hanya untuk localhost saat pengembangan.")
        }
        IntegrationRefusal::BadUrl(UrlRefusal::Credentials) => {
            invalid!(url => "Jangan menaruh nama pengguna dan kata sandi di alamat.")
        }
        IntegrationRefusal::BadUrl(UrlRefusal::Internal) => {
            invalid!(url => "Alamat itu mengarah ke jaringan internal dan tidak diizinkan.")
        }
        IntegrationRefusal::WeakSecret => invalid!(
            signing_secret => "Rahasia wajib diisi saat pertama kali, paling sedikit 24 karakter."
        ),
        IntegrationRefusal::NoEndpoint => invalid!(url => "Simpan titik akuntansi dulu."),
        IntegrationRefusal::NoReaderUrl => invalid!(url => "Isi alamat layanan pembaca struk."),
        IntegrationRefusal::UnknownDelivery => invalid!(delivery => "Pengiriman itu tidak ada."),
        IntegrationRefusal::NotFailed => {
            invalid!(delivery => "Hanya pengiriman yang gagal yang bisa dikirim ulang.")
        }
        IntegrationRefusal::NeedsDeclaration => invalid!(
            declared => "Centang pernyataan bahwa berkas struk boleh dikirim ke penyedia, lalu simpan lagi."
        ),
        IntegrationRefusal::BadProvider => invalid!(provider => "Pilih penyedia yang tersedia."),
    }
}

pub mod accounting_endpoints {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::EndpointForm;
    use crate::domains::integrations::delivery::http::responses::EndpointView;
    use crate::domains::integrations::{manage_endpoint, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let ports = ports();
        let endpoint = manage_endpoint::endpoint(&ports, workspace.scope()).await?;

        Ok(inertia::render(
            "integrations/Accounting",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                endpoint => endpoint.map(EndpointView::from),
                local_allowed => !laravel::config().app.env.is_production(),
            },
        ))
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<EndpointForm>) -> laravel::Result<Redirect> {
        let saved = manage_endpoint::save(&ports(), &workspace.tenant, &workspace.user, form.command()).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Titik akuntansi disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod receipt_readers {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::integrations::delivery::http::requests::ReaderForm;
    use crate::domains::integrations::delivery::http::responses::ReaderView;
    use crate::domains::integrations::{IntegrationRefusal, ports, read_receipt};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let settings = read_receipt::settings(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "integrations/Receipts",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                reader => ReaderView::from(settings),
                local_allowed => !laravel::config().app.env.is_production(),
            },
        ))
    }

    /// The reader's form calls its secret `secret`, where the accounting form calls it `signing_secret`.
    fn refuse(refusal: IntegrationRefusal) -> laravel::Result<()> {
        match refusal {
            IntegrationRefusal::WeakSecret => {
                invalid!(secret => "Rahasia wajib diisi saat pertama kali, paling sedikit 24 karakter.")
            }
            other => super::refuse(other),
        }
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<ReaderForm>) -> laravel::Result<Redirect> {
        let command = match form.command() {
            Ok(command) => command,
            Err(refusal) => {
                refuse(refusal)?;
                return Ok(Redirect::back().status(303));
            }
        };
        let saved = read_receipt::save(&ports(), &workspace.tenant, &workspace.user, command).await?;
        if let Err(refusal) = saved {
            refuse(refusal)?;
        }
        inertia::flash("toast", "Pembaca struk disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod accounting_endpoint_tests {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::ActionForm;
    use crate::domains::integrations::{manage_endpoint, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(_): Valid<ActionForm>) -> laravel::Result<Redirect> {
        let tried = manage_endpoint::test(&ports(), &workspace.tenant, &workspace.user).await?;
        match tried {
            Ok(outcome) => inertia::flash("toast", outcome.describe())?,
            Err(refusal) => super::refuse(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod accounting_deliveries {
    use laravel::inertia::{self, Page, props};

    use crate::domains::integrations::delivery::http::responses::DeliveryView;
    use crate::domains::integrations::{deliver_events, manage_endpoint, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let ports = ports();
        let scope = workspace.scope();
        let queue = deliver_events::queue(&ports, scope).await?;
        let endpoint = manage_endpoint::endpoint(&ports, scope).await?;
        let (configured, active) = (endpoint.is_some(), endpoint.is_some_and(|endpoint| endpoint.active));

        Ok(inertia::render(
            "integrations/Deliveries",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                configured => configured,
                active => active,
                pending => queue.pending,
                failed => queue.failed,
                accepted => queue.accepted,
                deliveries => queue.deliveries.iter().map(DeliveryView::from).collect::<Vec<_>>(),
            },
        ))
    }
}

pub mod accounting_delivery_resends {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::ActionForm;
    use crate::domains::integrations::{deliver_events, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Redirect> {
        let resent = deliver_events::resend(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = resent {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Dikirim ulang. Hasilnya tampil dalam semenit.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod webhook_subscriptions {
    //! A tenant's webhook subscriptions. For K19; there is no route to it yet.

    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::SubscriptionForm;
    use crate::domains::integrations::delivery::http::responses::SubscriptionView;
    use crate::domains::integrations::delivery::http::responses::subscription_status;
    use crate::domains::integrations::{manage_subscriptions, webhook_ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        match manage_subscriptions::list(&webhook_ports(), &workspace.tenant, &workspace.user).await? {
            Ok(all) => Ok(api_data(all.iter().map(SubscriptionView::from).collect::<Vec<_>>())),
            Err(refusal) => {
                let (status, code, message) = subscription_status(refusal);

                Ok(api_error(status, code, message))
            }
        }
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<SubscriptionForm>) -> laravel::Result<Response> {
        let (ports, draft) = (webhook_ports(), form.draft());

        match manage_subscriptions::create(&ports, &workspace.tenant, &workspace.user, draft).await? {
            Ok(made) => Ok(api_data(SubscriptionView::from(&made))),
            Err(refusal) => {
                let (status, code, message) = subscription_status(refusal);

                Ok(api_error(status, code, message))
            }
        }
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<SubscriptionForm>,
    ) -> laravel::Result<Response> {
        let (ports, change) = (webhook_ports(), form.change());

        match manage_subscriptions::update(&ports, &workspace.tenant, &workspace.user, id, change).await? {
            Ok(changed) => Ok(api_data(SubscriptionView::from(&changed))),
            Err(refusal) => {
                let (status, code, message) = subscription_status(refusal);

                Ok(api_error(status, code, message))
            }
        }
    }
}

pub mod webhook_subscription_activations {
    //! Switching a subscription on and off. For K19; there is no route to it yet.

    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::ActionForm;
    use crate::domains::integrations::delivery::http::responses::SubscriptionView;
    use crate::domains::integrations::delivery::http::responses::subscription_status;
    use crate::domains::integrations::{manage_subscriptions, webhook_ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Response> {
        switch(workspace, id, true).await
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Response> {
        switch(workspace, id, false).await
    }

    async fn switch(workspace: Workspace, id: u64, active: bool) -> laravel::Result<Response> {
        let ports = webhook_ports();

        match manage_subscriptions::set_active(&ports, &workspace.tenant, &workspace.user, id, active).await? {
            Ok(changed) => Ok(api_data(SubscriptionView::from(&changed))),
            Err(refusal) => {
                let (status, code, message) = subscription_status(refusal);

                Ok(api_error(status, code, message))
            }
        }
    }
}

pub mod webhook_subscription_secrets {
    //! Rotating the secret of a subscription. For K19; there is no route to it yet.

    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::SubscriptionSecretForm;
    use crate::domains::integrations::delivery::http::responses::SubscriptionView;
    use crate::domains::integrations::delivery::http::responses::subscription_status;
    use crate::domains::integrations::{manage_subscriptions, webhook_ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<SubscriptionSecretForm>,
    ) -> laravel::Result<Response> {
        let ports = webhook_ports();
        let secret = form.secret.clone();

        match manage_subscriptions::rotate_secret(&ports, &workspace.tenant, &workspace.user, id, secret).await? {
            Ok(changed) => Ok(api_data(SubscriptionView::from(&changed))),
            Err(refusal) => {
                let (status, code, message) = subscription_status(refusal);

                Ok(api_error(status, code, message))
            }
        }
    }
}

pub mod webhook_deliveries {
    //! A subscription's latest deliveries. For K19; there is no route to it yet.

    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::responses::WebhookDeliveryView;
    use crate::domains::integrations::delivery::http::responses::subscription_status;
    use crate::domains::integrations::{deliver_webhooks, webhook_ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        match deliver_webhooks::history(&webhook_ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(all) => Ok(api_data(all.iter().map(WebhookDeliveryView::from).collect::<Vec<_>>())),
            Err(refusal) => {
                let (status, code, message) = subscription_status(refusal);

                Ok(api_error(status, code, message))
            }
        }
    }
}

pub mod webhook_delivery_resends {
    //! Sending a failed webhook again. For K19; there is no route to it yet.

    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::ActionForm;
    use crate::domains::integrations::delivery::http::responses::subscription_status;
    use crate::domains::integrations::{deliver_webhooks, webhook_ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Response> {
        match deliver_webhooks::resend(&webhook_ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => Ok(api_data(id)),
            Err(refusal) => {
                let (status, code, message) = subscription_status(refusal);

                Ok(api_error(status, code, message))
            }
        }
    }
}

pub mod inbound_webhooks {
    //! What another system reports. It has no token: what it signs is checked instead.

    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::integrations::receive_webhook::{self, Received};
    use crate::domains::integrations::{Incoming, inbox_ports};
    use crate::shared::errors::api_error;

    pub async fn store(Params(provider): Params<String>, request: Request) -> laravel::Result<Response> {
        let header = |name: &str| request.header(name).unwrap_or_default().to_owned();
        let (event_id, timestamp) = (header("x-event-id"), header("x-provider-timestamp"));
        let signature = header("x-provider-signature");
        let content = request.content().map(|content| content.to_vec()).unwrap_or_default();
        let incoming = Incoming {
            provider: &provider,
            event_id: &event_id,
            timestamp: &timestamp,
            signature: &signature,
            content: &content,
        };

        Ok(match receive_webhook::receive(&inbox_ports(), incoming).await? {
            Received::Accepted => Json(json!({ "status": "accepted" })).into_response().with_status(202),
            Received::Duplicate => Json(json!({ "status": "duplicate" })).into_response(),
            Received::Unknown => api_error(404, "not_found", "Data tidak ditemukan."),
            Received::Forged => api_error(401, "unauthenticated", "Tanda tangan webhook tidak berlaku."),
            Received::Unreadable => api_error(422, "validation_failed", "Event tidak dikenal."),
        })
    }
}
