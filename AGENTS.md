# HRMS

HRMS is a Laravel for Rust application for employee records, import/export, and per-employee permissions. It has no login of its own: people sign in through the platform SSO with the `sso-sas` package (path dependency `../SSO-AUTH/packages/sso-sas`). The frontend is Inertia + Vue 3 + TypeScript + Tailwind + shadcn-vue.

## Project Layout

The layout is the one drawn in `docs/04_Architecture/Domain_Modular_Architecture.md` §3 and §4. `src/testing/architecture_tests.rs` and `resources/js/architecture.test.ts` fail on anything outside it: change the document first, never the tree alone.

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, auth, routing, middleware, and what the platform's account events do (composition of shared and domains).
- `src/routes/` — `web.rs`, and `api.rs` for other systems, which call with an access token (`/api/v1/hrms/context` and `/api/v1/hrms/employees`), for attendance machines (`devices`: `/iclock`, admitted by serial number), for kiosks (`/api/v1/hrms/kiosk`, admitted by the kiosk's own token), and for the platform's support staff (`/api/v1/hrms/support/operations/{operation}`, admitted by an order the platform signed, never by an access token). Nothing else.
- `src/domains/<domain>/` — One business domain: `delivery/http/{handlers,requests,responses}.rs`, `application/{services/,commands.rs,ports.rs}`, `domain/{policies,errors,repositories}.rs` and entities, `infrastructure/` (PostgreSQL and platform adapters), `tests/`. Its `mod.rs` is the only `mod.rs`: it declares every module below it and is the only thing other code imports. `handlers.rs` holds one `pub mod <resource>` per resource. A domain not built yet has these files empty.
- `src/shared/` — Cross-cutting code that depends on no domain: `auth`, `tenancy` (`tenancy::run` is the only way into a tenant's database), `database`, `errors`, `audit`, `events` (outbox and correlation id), `files`, `notifications`, `pagination`. Its tests are in the module's `tests/`.
- `src/testing/` — Test support, compiled only for tests: application configuration (`testing::configure`) on a real PostgreSQL server (`TEST_DATABASE_URL`, a user that may create databases and roles), shared helpers (`testing::fixtures`), and the whole application's own tests. There is no `tests/` folder at the root.
- `crates/attendance-connector/` — A separate binary for an office computer that reads the attendance machines' software and posts to the signed machine API. It uses none of the application's code; `cargo test --workspace` includes it.
- `database/tenant/` — Migrations of the tenant database's `hrms` schema, in the framework's default format (`Migration` and the schema builder). The platform compiles them in and applies them with the framework's migrator, so they use nothing but the framework and `spatie_permission`.
- `database/migrations/` — Migrations of the central database.
- `resources/js/domains/<domain>/` — `pages/`, `components/`, `composables/`, `api/`, `types/`, `schemas/` and `index.ts`, the domain's public contract.
- `resources/js/shared/` — `components/{ui,layout,feedback}`, `composables`, `lib`, `types`, `api`: what belongs to no domain.
- `resources/js/pages/` — `Welcome`, `Workspaces`, `Error` and `Notifications`, and for each domain page a one-line `.vue` entry named as the server renders it.
- `resources/views/app.html` — Root HTML template.

## Commands

- Run tests: `cargo test` (filter by name, e.g. `cargo test health`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run -- <command>` if the `laravel` CLI is not installed
- Lint Rust: `cargo clippy --all-targets`
- Format Rust: `cargo fmt`
- Typecheck frontend: `npm run types:check`
- Test frontend: `npm test`
- Lint/format frontend: `npm run check` / `npm run check:fix`
- Build frontend assets: `npm run build`

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection. Domains follow the layers of the architecture document, with repository traits for what a use case really reads and writes; add no abstraction beyond that. `src/testing/architecture_tests.rs` and `resources/js/architecture.test.ts` enforce the layout and the dependency rules. Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. A test goes in the `tests/` folder of what it tests (`src/domains/<domain>/tests/`, `src/shared/<module>/tests/`, or `src/testing/` for the whole application), in a `*_tests.rs` file declared by that module. Start from `testing::fixtures::create` and sign in with `testing::fixtures::sign_in`, not `testing::create`: the SSO provider needs the `SSO_SAS_*` settings. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.
- HRMS is database-per-tenant (`docs/01_PRD/PRD_Enterprise_HRMS_Lengkap.md` §4.3). Employees, audit events, roles and permissions are in the tenant's own database; accounts, tenants, sessions, cache and queue are central, and their models name `connection = "postgres"`. Build tenant queries inside `tenancy::run`: a query is tied to a connection when it is built. A new tenant table is a new `YYYY_MM_DD_HHMMSS_<name>.rs` in `database/tenant/`; never edit an applied file (nothing detects it, the change just never runs). It has no foreign key to a central table.
- Every domain table also has a `tenant_id`, and every domain query is filtered by the active tenant, never by request input.
- A test reads or writes a tenant's rows inside `fixtures::in_tenant(slug, ..)`. Each database numbers its own rows, so ids overlap between tenants.
- The UI is in Indonesian. The product is named by `APP_NAME`; do not hard-code it in pages or messages.
- Every control is a shadcn-vue component from `resources/js/shared/components/ui` (`OptionSelect`, `DatePicker`, `FilePicker`, ...), never a native one; `resources/js/architecture.test.ts` fails on it. Add a missing component with the shadcn-vue CLI, then check what it changed in `resources/css` and existing components. Every page passes a short `guide` to `PageHeader` that says how to use it, naming only what the person may do. The guide also lists the page's `tour`: each step points at an element marked `data-tour`, and a step whose element is not on the screen is left out.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `inertia-frontend` — Building Inertia v3 + Vue 3 + TypeScript pages, forms, shared props, and Vite Plus assets.
