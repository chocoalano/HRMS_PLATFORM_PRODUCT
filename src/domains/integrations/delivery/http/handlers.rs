//! The accounting endpoint, and the queue of what was sent to it.

use laravel::validation::invalid;

use crate::domains::integrations::delivery::http::responses::{
    dead_letter_message, incident_message, reconciliation_message, subscription_status,
};
use crate::domains::integrations::{
    DeadLetterRefusal, IncidentRefusal, IntegrationRefusal, ReconciliationRefusal, Source, SubscriptionRefusal,
    UrlRefusal,
};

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

/// What a refusal of the subscriptions is: what the person may not do is `403`, what is not there `404`,
/// and what they can correct is said beside the field.
fn refuse_subscription(refusal: SubscriptionRefusal) -> laravel::Result<()> {
    let (_, _, message) = subscription_status(refusal);
    match refusal {
        SubscriptionRefusal::NotAllowed => Err(laravel::abort_with(403, message)),
        SubscriptionRefusal::UnknownSubscription | SubscriptionRefusal::UnknownDelivery => {
            Err(laravel::abort_with(404, message))
        }
        SubscriptionRefusal::BadName => invalid!(name => message),
        SubscriptionRefusal::BadUrl(_) => invalid!(url => message),
        SubscriptionRefusal::BadPattern => invalid!(patterns => message),
        SubscriptionRefusal::UnconfirmedEverything => invalid!(everything => message),
        SubscriptionRefusal::BadSecret(_) => invalid!(secret => message),
        SubscriptionRefusal::NotFailed | SubscriptionRefusal::Inactive | SubscriptionRefusal::TooMany => {
            invalid!(subscription => message)
        }
    }
}

/// The source a page or an address names, if it is one of the five.
fn source_of(text: &str) -> Option<Source> {
    Source::ALL.into_iter().find(|source| source.as_str() == text)
}

/// Why an item of the queue was not sent again or set aside.
fn refuse_dead_letter(refusal: DeadLetterRefusal) -> laravel::Result<()> {
    let message = dead_letter_message(refusal);
    match refusal {
        DeadLetterRefusal::NotAllowed => Err(laravel::abort_with(403, message)),
        DeadLetterRefusal::NoReason | DeadLetterRefusal::ReasonTooLong => invalid!(reason => message),
        DeadLetterRefusal::TooMany => invalid!(items => message),
        DeadLetterRefusal::NotFailed | DeadLetterRefusal::Inactive => invalid!(letter => message),
    }
}

/// Why a reconciliation was not run or what was missing not sent again.
fn refuse_reconciliation(refusal: ReconciliationRefusal) -> laravel::Result<()> {
    let message = reconciliation_message(&refusal);
    match refusal {
        ReconciliationRefusal::NotAllowed => Err(laravel::abort_with(403, message)),
        ReconciliationRefusal::UnknownRun => Err(laravel::abort_with(404, message)),
        ReconciliationRefusal::UnknownSubscription | ReconciliationRefusal::Inactive => {
            invalid!(subscription => message)
        }
        ReconciliationRefusal::BadWindow | ReconciliationRefusal::WindowTooLarge => invalid!(to => message),
        ReconciliationRefusal::BeyondRetention => invalid!(from => message),
        ReconciliationRefusal::BadList(_) => invalid!(file => message),
        ReconciliationRefusal::NotAListRun | ReconciliationRefusal::AlreadyRedelivered => {
            invalid!(reconciliation => message)
        }
    }
}

/// Why an incident was not opened or moved on, or a target not set.
fn refuse_incident(refusal: IncidentRefusal) -> laravel::Result<()> {
    let message = incident_message(refusal);
    match refusal {
        IncidentRefusal::NotAllowed => Err(laravel::abort_with(403, message)),
        IncidentRefusal::UnknownIncident => Err(laravel::abort_with(404, message)),
        IncidentRefusal::BadTitle => invalid!(title => message),
        IncidentRefusal::BadNote => invalid!(note => message),
        IncidentRefusal::BadReference => invalid!(reference_id => message),
        IncidentRefusal::BadTarget => invalid!(respond_minutes => message),
        IncidentRefusal::WrongState => invalid!(incident => message),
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

pub mod subscriptions {
    //! The receivers of a tenant's events: registered, changed, and listed with how each secret is kept, and
    //! never with the secret.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::SubscriptionForm;
    use crate::domains::integrations::delivery::http::responses::{
        SecretRulesView, SubscriptionView, catalog, subscription_status,
    };
    use crate::domains::integrations::{manage_subscriptions, tenant_prefix, webhook_ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "integrations/Subscriptions",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                events => catalog(),
                rules => SecretRulesView::of(&workspace.tenant),
                local_allowed => !laravel::config().app.env.is_production(),
                subscriptions => inertia::defer(async move || -> laravel::Result<Vec<SubscriptionView>> {
                    tenancy::run(&tenant, async || {
                        match manage_subscriptions::list(&webhook_ports(), &tenant, &user).await? {
                            Ok(all) => {
                                let prefix = tenant_prefix(&tenant.sso_tenant_id);

                                Ok(all.iter().map(|one| SubscriptionView::of(one, &prefix)).collect())
                            }
                            Err(refusal) => Err(laravel::abort_with(403, subscription_status(refusal).2)),
                        }
                    })
                    .await
                }),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<SubscriptionForm>) -> laravel::Result<Redirect> {
        let draft = form.draft();
        match manage_subscriptions::create(&webhook_ports(), &workspace.tenant, &workspace.user, draft).await? {
            Ok(_) => inertia::flash("toast", "Langganan disimpan.")?,
            Err(refusal) => super::refuse_subscription(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    /// Changes where it goes and what it asks for. The secret is rotated on its own.
    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<SubscriptionForm>,
    ) -> laravel::Result<Redirect> {
        if form.secret.as_deref().is_some_and(|secret| !secret.trim().is_empty()) {
            laravel::validation::invalid!(secret => "Rahasia diganti lewat Putar rahasia, bukan di sini.");
        }
        let change = form.change();
        match manage_subscriptions::update(&webhook_ports(), &workspace.tenant, &workspace.user, id, change).await? {
            Ok(_) => inertia::flash("toast", "Langganan diperbarui.")?,
            Err(refusal) => super::refuse_subscription(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod subscription_activations {
    //! Switching a subscription on, which is making its activation, and off, which is taking it away.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::ActionForm;
    use crate::domains::integrations::{manage_subscriptions, webhook_ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Redirect> {
        switch(workspace, id, true).await
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Redirect> {
        switch(workspace, id, false).await
    }

    async fn switch(workspace: Workspace, id: u64, active: bool) -> laravel::Result<Redirect> {
        let ports = webhook_ports();
        match manage_subscriptions::set_active(&ports, &workspace.tenant, &workspace.user, id, active).await? {
            Ok(_) if active => inertia::flash("toast", "Langganan dinyalakan.")?,
            Ok(_) => inertia::flash(
                "toast",
                "Langganan dimatikan. Tidak ada yang dikirim sampai dinyalakan lagi.",
            )?,
            Err(refusal) => super::refuse_subscription(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod subscription_secrets {
    //! Rotating the secret of a subscription: the new one signs from now, and the old one beside it for a day.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::SubscriptionSecretForm;
    use crate::domains::integrations::{manage_subscriptions, webhook_ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<SubscriptionSecretForm>,
    ) -> laravel::Result<Redirect> {
        let ports = webhook_ports();
        match manage_subscriptions::rotate_secret(&ports, &workspace.tenant, &workspace.user, id, form.secret).await? {
            Ok(_) => inertia::flash("toast", "Rahasia diputar. Beri tahu penerima.")?,
            Err(refusal) => super::refuse_subscription(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod dead_letters {
    //! The queue of what failed, from five sources in one list: what is in it, and setting an item aside.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::{DeadLetterQuery, DiscardForm};
    use crate::domains::integrations::delivery::http::responses::{
        DeadLetterItemView, DeadLetterView, dead_letter_message,
    };
    use crate::domains::integrations::{
        BULK_MAX, DeadLetterRefusal, REASON_MAX, dead_letter_ports, manage_dead_letters, manage_subscriptions,
        webhook_ports,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace, Query(asked): Query<DeadLetterQuery>) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let source = asked.source.as_deref().and_then(super::source_of);
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "integrations/DeadLetters",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                source => source.map_or("", |one| one.as_str()),
                bulk_max => BULK_MAX,
                reason_max => REASON_MAX,
                letters => inertia::defer(async move || -> laravel::Result<Vec<DeadLetterView>> {
                    tenancy::run(&tenant, async || {
                        let found = match manage_dead_letters::list(&dead_letter_ports(), &tenant, &user, source).await? {
                            Ok(found) => found,
                            Err(_) => return Err(laravel::abort_with(403, "Anda tidak berhak mengelola antrean gagal.")),
                        };
                        let subscriptions = match manage_subscriptions::list(&webhook_ports(), &tenant, &user).await? {
                            Ok(all) => all,
                            Err(_) => return Err(laravel::abort_with(403, "Anda tidak berhak mengelola integrasi.")),
                        };

                        Ok(found.iter().map(|letter| DeadLetterView::of(letter, &subscriptions)).collect())
                    })
                    .await
                }),
            },
        ))
    }

    /// One item with its content masked by what the catalog promises of its event.
    pub async fn show(workspace: Workspace, Params((source, id)): Params<(String, u64)>) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let Some(source) = super::source_of(&source) else {
            return Err(laravel::abort_with(404, "Sumber itu tidak dikenal."));
        };
        let (tenant, user) = (&workspace.tenant, &workspace.user);
        let (letter, masked) = match manage_dead_letters::show(&dead_letter_ports(), tenant, user, source, id).await? {
            Ok(found) => found,
            Err(DeadLetterRefusal::NotAllowed) => {
                return Err(laravel::abort_with(403, "Anda tidak berhak mengelola antrean gagal."));
            }
            Err(refusal) => return Err(laravel::abort_with(404, dead_letter_message(refusal))),
        };
        let subscriptions = match manage_subscriptions::list(&webhook_ports(), tenant, user).await? {
            Ok(all) => all,
            Err(_) => return Err(laravel::abort_with(403, "Anda tidak berhak mengelola integrasi.")),
        };

        Ok(inertia::render(
            "integrations/DeadLetter",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                source => source.as_str(),
                id => id,
                item => DeadLetterItemView::of(&letter, &masked, &subscriptions),
            },
        ))
    }

    /// Sets the item aside: it is marked and not deleted, and the reason stays beside it.
    pub async fn destroy(
        workspace: Workspace,
        Params((source, id)): Params<(String, u64)>,
        Valid(form): Valid<DiscardForm>,
    ) -> laravel::Result<Redirect> {
        let Some(source) = super::source_of(&source) else {
            return Err(laravel::abort_with(404, "Sumber itu tidak dikenal."));
        };
        let ports = dead_letter_ports();
        match manage_dead_letters::discard(&ports, &workspace.tenant, &workspace.user, source, id, &form.reason).await?
        {
            Ok(()) => inertia::flash("toast", "Butir dibuang dari antrean.")?,
            Err(refusal) => super::refuse_dead_letter(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod dead_letter_resends {
    //! Sending a failed item again, as it was: one, or several of one source together.

    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::integrations::delivery::http::requests::{ActionForm, ResendManyForm};
    use crate::domains::integrations::{dead_letter_ports, manage_dead_letters};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params((source, id)): Params<(String, u64)>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Redirect> {
        let Some(source) = super::source_of(&source) else {
            return Err(laravel::abort_with(404, "Sumber itu tidak dikenal."));
        };
        let ports = dead_letter_ports();
        match manage_dead_letters::resend(&ports, &workspace.tenant, &workspace.user, source, id).await? {
            Ok(()) => inertia::flash("toast", "Dikirim ulang. Hasilnya tampil sesudah pengiriman berikutnya.")?,
            Err(refusal) => super::refuse_dead_letter(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    /// A batch of one source: each item stands on its own, and the ones that cannot be sent are counted.
    pub async fn bulk(
        workspace: Workspace,
        Params(source): Params<String>,
        Valid(form): Valid<ResendManyForm>,
    ) -> laravel::Result<Redirect> {
        let Some(source) = super::source_of(&source) else {
            return Err(laravel::abort_with(404, "Sumber itu tidak dikenal."));
        };
        if form.items.is_empty() {
            invalid!(items => "Pilih butir yang akan dikirim ulang.");
        }
        let ports = dead_letter_ports();
        match manage_dead_letters::resend_many(&ports, &workspace.tenant, &workspace.user, source, &form.items).await? {
            Ok(done) if done.refused.is_empty() => {
                inertia::flash("toast", format!("{} butir dikirim ulang.", done.resent.len()))?;
            }
            Ok(done) => inertia::flash(
                "toast",
                format!(
                    "{} butir dikirim ulang, {} dilewati karena sudah tidak ada di antrean gagal.",
                    done.resent.len(),
                    done.refused.len()
                ),
            )?,
            Err(refusal) => super::refuse_dead_letter(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod reconciliations {
    //! Checking what HRMS made for a receiver against the list of event ids the receiver gives.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::integrations::delivery::http::requests::ReconciliationForm;
    use crate::domains::integrations::delivery::http::responses::{LimitsView, RunDetail, RunView, SubscriptionChoice};
    use crate::domains::integrations::{
        PAYROLL_RECONCILIATION_PATH, manage_subscriptions, reconcile_events, reconciliation_ports, webhook_ports,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        page(workspace, None).await
    }

    /// One run, with the ids it found.
    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let found = reconcile_events::run(&reconciliation_ports(), &workspace.tenant, &workspace.user, id).await?;
        let run = match found {
            Ok(run) => run,
            Err(refusal) => {
                return Err(laravel::abort_with(
                    404,
                    crate::domains::integrations::delivery::http::responses::reconciliation_message(&refusal),
                ));
            }
        };

        page(workspace, Some(run)).await
    }

    async fn page(workspace: Workspace, open: Option<crate::domains::integrations::Run>) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let subscriptions =
            match manage_subscriptions::list(&webhook_ports(), &workspace.tenant, &workspace.user).await? {
                Ok(all) => all,
                Err(_) => return Err(laravel::abort_with(403, "Anda tidak berhak mengelola integrasi.")),
            };
        let selected = open.map(|run| RunDetail::of(&run, &subscriptions));
        let choices: Vec<SubscriptionChoice> = subscriptions.iter().map(SubscriptionChoice::from).collect();
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "integrations/Reconciliation",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                today => tenancy::today().to_string(),
                subscriptions => choices,
                limits => LimitsView::current(),
                payroll_path => PAYROLL_RECONCILIATION_PATH,
                selected => selected,
                runs => inertia::defer(async move || -> laravel::Result<Vec<RunView>> {
                    tenancy::run(&tenant, async || {
                        let found = match reconcile_events::runs(&reconciliation_ports(), &tenant, &user).await? {
                            Ok(found) => found,
                            Err(_) => return Err(laravel::abort_with(403, "Anda tidak berhak mengelola integrasi.")),
                        };
                        let subscriptions = match manage_subscriptions::list(&webhook_ports(), &tenant, &user).await? {
                            Ok(all) => all,
                            Err(_) => return Err(laravel::abort_with(403, "Anda tidak berhak mengelola integrasi.")),
                        };

                        Ok(found.iter().map(|run| RunView::of(run, &subscriptions)).collect())
                    })
                    .await
                }),
            },
        ))
    }

    /// Runs the check: without a file, the internal one; with one, against what the receiver holds.
    pub async fn store(workspace: Workspace, Valid(form): Valid<ReconciliationForm>) -> laravel::Result<Redirect> {
        let (from, to) = form.window()?;
        let ports = reconciliation_ports();
        let ran = if form.is_list() {
            let Some(subscription) = form.subscription else {
                invalid!(subscription => "Pilih langganan penerima.");
            };
            let Some(file) = form.file.as_ref() else {
                invalid!(file => "Pilih berkas daftar ID.");
            };
            let bytes = file.bytes().await?;
            reconcile_events::against_list(
                &ports,
                &workspace.tenant,
                &workspace.user,
                subscription,
                from,
                to,
                &bytes,
            )
            .await?
        } else {
            reconcile_events::internal(&ports, &workspace.tenant, &workspace.user, from, to).await?
        };

        match ran {
            Ok(run) => {
                inertia::flash("toast", "Pemeriksaan selesai.")?;

                Ok(Redirect::to(format!("/integrations/reconciliation/{}", run.id)).status(303))
            }
            Err(refusal) => {
                super::refuse_reconciliation(refusal)?;

                Ok(Redirect::back().status(303))
            }
        }
    }
}

pub mod reconciliation_redeliveries {
    //! Sending again what the receiver lacked, once for a run.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::ActionForm;
    use crate::domains::integrations::{reconcile_events, reconciliation_ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = reconciliation_ports();
        match reconcile_events::redeliver_missing(&ports, &workspace.tenant, &workspace.user, id).await? {
            Ok(done) => inertia::flash(
                "toast",
                format!(
                    "Dikirim ulang: {} dibuat, {} dijadwalkan lagi, {} masih menunggu, {} dilewati.",
                    done.created, done.requeued, done.waiting, done.skipped
                ),
            )?,
            Err(refusal) => super::refuse_reconciliation(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod integration_health {
    //! How the connections to other systems are doing, worked out when the page is opened.

    use laravel::inertia::{self, Page, props};

    use crate::domains::integrations::delivery::http::responses::HealthView;
    use crate::domains::integrations::{health_ports, read_health};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "integrations/Health",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                health => inertia::defer(async move || -> laravel::Result<HealthView> {
                    tenancy::run(&tenant, async || {
                        match read_health::read(&health_ports(), &tenant, &user).await? {
                            Ok(health) => Ok(HealthView::from(&health)),
                            Err(_) => Err(laravel::abort_with(403, "Anda tidak berhak mengelola integrasi.")),
                        }
                    })
                    .await
                }),
            },
        ))
    }
}

pub mod incidents {
    //! What support keeps about a trouble with a connection, with the clock of the service level where a
    //! target was agreed.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::IncidentForm;
    use crate::domains::integrations::delivery::http::responses::{IncidentView, SlaTargetView};
    use crate::domains::integrations::{incident_ports, manage_incidents};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::INTEGRATIONS_MANAGE)
            .await?;
        let ports = incident_ports();
        let targets = match manage_incidents::targets(&ports, &workspace.tenant, &workspace.user).await? {
            Ok(agreed) => agreed
                .iter()
                .map(|(severity, targets)| SlaTargetView::of(*severity, targets))
                .collect::<Vec<_>>(),
            Err(refusal) => {
                return Err(laravel::abort_with(
                    403,
                    crate::domains::integrations::delivery::http::responses::incident_message(refusal),
                ));
            }
        };
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "integrations/Incidents",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                targets => targets,
                incidents => inertia::defer(async move || -> laravel::Result<Vec<IncidentView>> {
                    tenancy::run(&tenant, async || {
                        let ports = incident_ports();
                        match manage_incidents::list(&ports, &tenant, &user).await? {
                            Ok(all) => {
                                let names = manage_incidents::names(&ports, &all).await?;

                                Ok(all.iter().map(|one| IncidentView::of(one, &names)).collect())
                            }
                            Err(refusal) => Err(laravel::abort_with(403, crate::domains::integrations::delivery::http::responses::incident_message(refusal))),
                        }
                    })
                    .await
                }),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<IncidentForm>) -> laravel::Result<Redirect> {
        let draft = form.draft()?;
        match manage_incidents::open(&incident_ports(), &workspace.tenant, &workspace.user, draft).await? {
            Ok(_) => inertia::flash("toast", "Insiden dibuka.")?,
            Err(refusal) => super::refuse_incident(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod incident_acknowledgements {
    //! Saying that somebody has taken the incident up.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::ActionForm;
    use crate::domains::integrations::{incident_ports, manage_incidents};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Redirect> {
        match manage_incidents::acknowledge(&incident_ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(_) => inertia::flash("toast", "Insiden diakui.")?,
            Err(refusal) => super::refuse_incident(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod incident_mitigations {
    //! Saying what was done to hold the trouble back.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::IncidentNoteForm;
    use crate::domains::integrations::{incident_ports, manage_incidents};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<IncidentNoteForm>,
    ) -> laravel::Result<Redirect> {
        match manage_incidents::mitigate(&incident_ports(), &workspace.tenant, &workspace.user, id, &form.note).await? {
            Ok(_) => inertia::flash("toast", "Mitigasi dicatat.")?,
            Err(refusal) => super::refuse_incident(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod incident_resolutions {
    //! Closing an incident with what ended it.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::IncidentNoteForm;
    use crate::domains::integrations::{incident_ports, manage_incidents};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<IncidentNoteForm>,
    ) -> laravel::Result<Redirect> {
        match manage_incidents::resolve(&incident_ports(), &workspace.tenant, &workspace.user, id, &form.note).await? {
            Ok(_) => inertia::flash("toast", "Insiden diselesaikan.")?,
            Err(refusal) => super::refuse_incident(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod sla_targets {
    //! What the client agreed to for a severity. There is no default, and empty is none.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::integrations::delivery::http::requests::SlaTargetForm;
    use crate::domains::integrations::{Severity, incident_ports, manage_incidents};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(severity): Params<String>,
        Valid(form): Valid<SlaTargetForm>,
    ) -> laravel::Result<Redirect> {
        let Some(severity) = Severity::parse(&severity) else {
            return Err(laravel::abort_with(404, "Tingkat itu tidak dikenal."));
        };
        let ports = incident_ports();
        match manage_incidents::set_targets(&ports, &workspace.tenant, &workspace.user, severity, form.targets())
            .await?
        {
            Ok(_) => inertia::flash("toast", "Target SLA disimpan.")?,
            Err(refusal) => super::refuse_incident(refusal)?,
        }

        Ok(Redirect::back().status(303))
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
