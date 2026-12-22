use std::sync::Arc;

use laravel::Application;
use laravel::config::cache::StoreConfig;
use laravel::config::queue::{ConnectionConfig, FailedJobs};
use laravel::foundation::ApplicationBuilder;
use laravel::inertia;
use laravel::model;
use spatie_permission::{PermissionConfig, TeamRole, service_provider};

use crate::domains::ats::{OfferSignatures, SeatReturns};
use crate::domains::attendance::{BiometricsConfig, TimeOff};
use crate::domains::cash_advance::Wages;
use crate::domains::earned_wage::Accrual;

use crate::domains::employees::{ESignConsumer, ESignWebhook, NoShows, OrgPeople, OtherSignatures};
use crate::domains::integrations::{InboundConsumers, Outcomes, WebhookFanout};
use crate::domains::leave::LeaveTimeOff;
use crate::domains::lms::RuleNames;
use crate::domains::organization::{BranchAudience, NameKeepers, PayCalendar, People};
use crate::domains::payroll::{PayrollAccrual, PayrollCalendar, PayrollOutcomes, PayrollWages};
use crate::domains::performance::CycleNames;
use crate::routes;
use crate::shared::auth::User;
use crate::shared::auth::client::Proxies;
use crate::shared::auth::inertia::HandleInertiaRequests;
use crate::shared::database::start_on_central;
use crate::shared::events::{Fanout, Webhook, correlate};
use crate::shared::tenancy::branch_access::Audience;
use crate::shared::tenancy::{CENTRAL, Tenancy};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(service_provider::<User, TeamRole>());
            providers.add(sso_sas::service_provider::<User>());
        })
        // The organization asks who the people are without knowing who keeps their records, and
        // attendance asks who is away without knowing who keeps leave.
        .with_services(|app| {
            app.instance_as::<dyn People>(Arc::new(OrgPeople));
            // Renaming a department or position reaches what else is kept under the name.
            app.instance(NameKeepers(vec![Arc::new(RuleNames), Arc::new(CycleNames)]));
            app.instance_as::<dyn Audience>(Arc::new(BranchAudience));
            app.instance_as::<dyn TimeOff>(Arc::new(LeaveTimeOff));
            app.instance_as::<dyn PayCalendar>(Arc::new(PayrollCalendar));
            app.instance_as::<dyn Wages>(Arc::new(PayrollWages));
            // Earned wage asks where someone's pay stands without knowing who figures it.
            app.instance_as::<dyn Accrual>(Arc::new(PayrollAccrual));
            // Integrations tells payroll how a delivery ended without knowing what a period is.
            app.instance_as::<dyn Outcomes>(Arc::new(PayrollOutcomes));
            // The outbox's relay passes each event on without knowing who subscribed.
            app.instance_as::<dyn Fanout>(Arc::new(WebhookFanout));
            // A signature report naming no employee letter may be an offer's; the records do not
            // know recruitment.
            app.instance_as::<dyn OtherSignatures>(Arc::new(OfferSignatures));
            // What other systems send in is taken by the domain it is about; integrations knows none.
            app.instance(InboundConsumers(vec![Arc::new(ESignConsumer)]));
            // Someone removed before their first day gives back the seat they were hired into.
            app.instance_as::<dyn NoShows>(Arc::new(SeatReturns));
        })
        // A role is held within one tenant, and `tenants.id` is the team id. Permissions are exact
        // names: `PERMISSION_WILDCARD` in the environment must not make a grant cover others.
        .with_config(|config, _| {
            let permissions = config.section_mut::<PermissionConfig>();
            permissions.teams = true;
            permissions.enable_wildcard_permission = false;
        })
        // Sessions, the cache (with the SSO grants in it) and the queue are central. Without a
        // named connection they would follow a request into a tenant's database.
        .with_config(|config, _| {
            config.session.connection = Some(CENTRAL.to_owned());
            for store in config.cache.stores.values_mut() {
                if let StoreConfig::Database(store) = store {
                    store.connection = Some(CENTRAL.to_owned());
                    store.lock_connection = Some(CENTRAL.to_owned());
                }
            }
            for connection in config.queue.connections.values_mut() {
                if let ConnectionConfig::Database(queue) = connection {
                    queue.connection = Some(CENTRAL.to_owned());
                }
            }
            if let FailedJobs::Database(failed) = &mut config.queue.failed {
                failed.connection = Some(CENTRAL.to_owned());
            }
            config.queue.batches.connection = Some(CENTRAL.to_owned());
        })
        // Old input goes to the session, in the central database and in the clear.
        .with_errors(|errors, _| {
            errors.dont_flash(crate::domains::employees::IDENTITY_FIELDS);
            errors.dont_flash(crate::domains::integrations::SECRET_FIELDS);
            errors.dont_flash(crate::domains::ats::CANDIDATE_FIELDS);
            errors.dont_flash(crate::domains::performance::REVIEW_FIELDS);
            errors.dont_flash(crate::domains::performance::CONVERSATION_FIELDS);
            errors.dont_flash(crate::domains::performance::RESULT_FIELDS);
            errors.dont_flash(crate::domains::lms::LESSON_FIELDS);
            errors.dont_flash(crate::domains::lms::QUESTION_FIELDS);
        })
        .booted(|_| async {
            let config = laravel::config();
            config.section::<Tenancy>().check_for(&config.app.env)?;
            config.section::<Webhook>().check_for(&config.app.env)?;
            config.section::<ESignWebhook>().check()?;
            config.section::<BiometricsConfig>().check_for(&config.app.env)?;
            laravel::Result::Ok(())
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .routes(routes::api::devices)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            if let Some(proxies) = &config.section::<Proxies>().trusted {
                middleware.trust_proxies(proxies.split(',').map(str::trim).filter(|proxy| !proxy.is_empty()));
            }
            middleware.prepend(start_on_central);
            middleware.prepend(correlate);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}

/// What the platform's account events do here. It is composition: the account is shared, the
/// employees linked to it are their domain's.
mod account {
    use laravel::model::{create, update};
    use sso_sas::{Account, Identity};

    use crate::domains::employees::{link_account, ports};
    use crate::shared::auth::User;
    use crate::shared::tenancy::{self, Tenant, has_database, keep_memberships_in_step};

    impl Account for User {
        /// A deleted account stays anonymised: a late sync must not write the person's data back.
        async fn sync(identity: &Identity) -> laravel::Result<Self> {
            if let Some(user) = User::first_where(User::sub.eq(identity.sub.as_str())).await?
                && user.deleted_at.is_some()
            {
                return Ok(user);
            }

            let name = identity.name.clone().unwrap_or_default();
            let email = identity.email.clone().unwrap_or_default();
            let email_verified = identity.email_verified;

            let user = User::update_or_create(
                User::sub.eq(identity.sub.as_str()),
                create!(User {
                    name,
                    email,
                    email_verified,
                    ..
                }),
            )
            .await?;

            // Only the tenants the platform lets this person into, and only those already known here.
            let platform_ids: Vec<&str> = identity.tenants.iter().map(|tenant| tenant.id.as_str()).collect();
            let known = Tenant::query()
                .filter(Tenant::sso_tenant_id.is_in(platform_ids))
                .get()
                .await?;
            let admin_of: Vec<u64> = known
                .iter()
                .filter(|tenant| {
                    identity
                        .tenants
                        .iter()
                        .any(|one| one.id == tenant.sso_tenant_id && one.is_admin())
                })
                .map(|tenant| tenant.id)
                .collect();
            let tenant_ids: Vec<u64> = known.into_iter().map(|tenant| tenant.id).collect();
            keep_memberships_in_step(&user, &tenant_ids, &admin_of).await?;
            link_account::link_by_email(&ports(), &user, &tenant_ids).await?;

            Ok(user)
        }

        async fn suspended(sub: &str, suspended: bool) -> laravel::Result<()> {
            update!(User::query().filter(User::sub.eq(sub)) { suspended }).await?;
            Ok(())
        }

        /// The row stays so that audit events keep pointing at someone, but it no longer says who.
        /// The employees HR linked to it are HR's data and stay, unlinked, each in its tenant's trail.
        ///
        /// Each tenant is its own database, so this is not one transaction. A tenant that can't be
        /// reached does not keep the name: the others and the account are dealt with, and the failure
        /// is returned so that the platform tries again, which is safe to repeat.
        async fn deleted(sub: &str) -> laravel::Result<()> {
            let Some(user) = User::first_where(User::sub.eq(sub)).await? else {
                return Ok(());
            };

            let mut failed = None;
            for tenant in Tenant::query().order_by(Tenant::id.asc()).get().await? {
                let released = async {
                    if has_database(&tenant).await? {
                        tenancy::run(&tenant, async || {
                            link_account::release(&ports(), &tenant, user.id).await
                        })
                        .await?;
                    }

                    laravel::Result::Ok(())
                };
                if let Err(error) = released.await {
                    tracing::warn!(tenant_id = %tenant.sso_tenant_id, "deleted account not unlinked: {error}");
                    failed = Some(error);
                }
            }

            update!(User::query().filter(User::id.eq(user.id)) {
                name: "Akun dihapus",
                email: format!("deleted-{}@deleted.invalid", user.id),
                email_verified: false,
                deleted_at: Some(laravel::now().timestamp()),
            })
            .await?;

            failed.map_or(Ok(()), Err)
        }
    }
}
