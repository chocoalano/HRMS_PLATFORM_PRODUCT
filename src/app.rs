use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::inertia;
use laravel::model;
use spatie_permission::{PermissionConfig, TeamRole, service_provider};

use crate::http::middleware::HandleInertiaRequests;
use crate::models::User;
use crate::routes;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(service_provider::<User, TeamRole>());
            providers.add(sso_sas::service_provider::<User>());
        })
        // A role is held within one tenant, and `tenants.id` is the team id.
        .with_config(|config, _| {
            config.section_mut::<PermissionConfig>().teams = true;
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
