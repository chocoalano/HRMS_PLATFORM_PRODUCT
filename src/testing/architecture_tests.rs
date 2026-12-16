//! The dependency rules of `docs/04_Architecture/Domain_Modular_Architecture.md`, read from the
//! source. They need no database.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Every Rust file under `directory` of `src`, with its path from `src` and its code without
/// comments.
fn sources(directory: &str) -> Vec<(String, String)> {
    fn walk(at: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(at) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !path.ends_with("tests") {
                    walk(&path, found);
                }
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    if src.join(directory).is_file() {
        files.push(src.join(directory));
    } else {
        walk(&src.join(directory), &mut files);
    }
    files.sort();

    files
        .into_iter()
        .map(|path| {
            let name = path.strip_prefix(&src).unwrap().display().to_string();
            let code = fs::read_to_string(&path)
                .unwrap()
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            (name, code)
        })
        .collect()
}

fn domains() -> Vec<String> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/domains");
    fs::read_dir(directory)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// The domains of the contract's target layout (§3).
const DOMAINS: [&str; 16] = [
    "analytics",
    "approvals",
    "ats",
    "attendance",
    "cash_advance",
    "earned_wage",
    "employees",
    "integrations",
    "leave",
    "lms",
    "organization",
    "overtime",
    "payroll",
    "performance",
    "reimbursement",
    "statutory",
];

/// What every domain holds (§3.1), whether or not its feature is built.
const LAYERS: [&str; 14] = [
    "mod.rs",
    "delivery/http/handlers.rs",
    "delivery/http/requests.rs",
    "delivery/http/responses.rs",
    "application/commands.rs",
    "application/ports.rs",
    "application/services",
    "domain/policies.rs",
    "domain/errors.rs",
    "domain/repositories.rs",
    "infrastructure/mappers.rs",
    "tests",
    "tests/service_tests.rs",
    "tests/repository_tests.rs",
];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn entries(directory: &str) -> BTreeSet<String> {
    fs::read_dir(root().join(directory))
        .unwrap_or_else(|error| panic!("{directory}: {error}"))
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect()
}

fn names(expected: &[&str]) -> BTreeSet<String> {
    expected.iter().map(|name| (*name).to_owned()).collect()
}

/// Every Rust file of the crate, by its path from the crate root.
fn all_files() -> Vec<String> {
    fn walk(at: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(at) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    let mut files = Vec::new();
    for directory in ["src", "tests"] {
        walk(&root().join(directory), &mut files);
    }

    files
        .into_iter()
        .map(|path| path.strip_prefix(root()).unwrap().display().to_string())
        .collect()
}

#[test]
fn the_source_tree_is_the_one_the_contract_names() {
    assert_eq!(
        entries("src"),
        names(&["app.rs", "domains", "lib.rs", "main.rs", "routes", "shared", "testing"])
    );
    assert_eq!(entries("src/routes"), names(&["api.rs", "mod.rs", "web.rs"]));
    assert_eq!(
        entries("src/shared"),
        names(&[
            "audit",
            "auth",
            "database",
            "errors",
            "events",
            "files",
            "mod.rs",
            "notifications",
            "pagination",
            "tenancy",
        ])
    );
    let mut domains = names(&DOMAINS);
    domains.insert("mod.rs".to_owned());
    assert_eq!(entries("src/domains"), domains);
}

#[test]
fn every_domain_has_the_layers_of_the_contract() {
    let missing: Vec<String> = DOMAINS
        .iter()
        .flat_map(|domain| LAYERS.map(|layer| format!("src/domains/{domain}/{layer}")))
        .filter(|path| !root().join(path).exists())
        .collect();

    assert!(missing.is_empty(), "missing:\n{}", missing.join("\n"));
}

/// The files §3.1 names for the employees domain.
#[test]
fn employees_has_the_files_the_contract_names() {
    let missing: Vec<&str> = [
        "application/services/create_employee.rs",
        "application/services/update_employee.rs",
        "application/services/import_employees.rs",
        "application/services/export_employees.rs",
        "application/services/link_account.rs",
        "domain/employee.rs",
        "domain/employment.rs",
        "infrastructure/postgres_employee_repository.rs",
        "infrastructure/postgres_document_repository.rs",
    ]
    .into_iter()
    .filter(|file| !root().join("src/domains/employees").join(file).exists())
    .collect();

    assert!(missing.is_empty(), "missing: {missing:?}");
}

/// A domain's modules are declared in its own `mod.rs`, so its folders hold what §3.1 draws and
/// nothing else.
#[test]
fn a_domain_has_one_mod_file() {
    let nested: Vec<String> = all_files()
        .into_iter()
        .filter(|path| path.starts_with("src/domains/") && path.ends_with("/mod.rs"))
        .filter(|path| path.split('/').count() > 4)
        .collect();

    assert!(
        nested.is_empty(),
        "declare these in the domain's mod.rs:\n{}",
        nested.join("\n")
    );
}

#[test]
fn tests_live_beside_what_they_test() {
    assert!(!root().join("tests").exists(), "tests/ is still there");
    let elsewhere: Vec<String> = all_files()
        .into_iter()
        .filter(|path| !path.contains("/tests/") && !path.starts_with("src/testing/"))
        .filter(|path| {
            let code = fs::read_to_string(root().join(path)).unwrap();
            code.lines()
                .any(|line| line.starts_with("#[test]") || line.starts_with("#[laravel::test"))
        })
        .collect();

    assert!(elsewhere.is_empty(), "tests outside a tests folder: {elsewhere:?}");
}

/// Fails with every file of `files` that mentions one of `banned`.
fn forbid(rule: &str, files: Vec<(String, String)>, banned: &[&str]) {
    assert!(!files.is_empty(), "{rule}: there is nothing to check");
    let broken: Vec<String> = files
        .iter()
        .flat_map(|(name, code)| {
            banned
                .iter()
                .filter(|banned| code.contains(**banned))
                .map(move |banned| format!("  {name} uses `{banned}`"))
        })
        .collect();

    assert!(broken.is_empty(), "{rule}:\n{}", broken.join("\n"));
}

#[test]
fn shared_code_depends_on_no_domain() {
    forbid(
        "shared must not import a domain",
        sources("shared"),
        &["domains::", "crate::http"],
    );
}

#[test]
fn domain_rules_know_nothing_of_delivery_or_storage() {
    for domain in domains() {
        forbid(
            "domain rules stay free of HTTP, Inertia, SSO and the database",
            sources(&format!("domains/{domain}/domain")),
            &[
                "laravel::http",
                "laravel::inertia",
                "laravel::db",
                "laravel::model",
                "sso_sas",
                "sqlx",
                "crate::http",
                "application::",
                "delivery::",
                "infrastructure::",
            ],
        );
    }
}

#[test]
fn use_cases_return_no_pages() {
    for domain in domains() {
        forbid(
            "application services know no delivery",
            sources(&format!("domains/{domain}/application")),
            &["laravel::inertia", "delivery::", "crate::http", "Redirect"],
        );
    }
}

/// Use cases reach storage and the platform through ports, wired at the domain's root.
#[test]
fn use_cases_depend_on_ports() {
    for domain in domains() {
        forbid(
            "application services name no implementation",
            sources(&format!("domains/{domain}/application")),
            &["infrastructure::", "records::", "laravel::model", "::query()"],
        );
    }
}

#[test]
fn the_application_reaches_a_domain_through_its_root() {
    for domain in domains() {
        let layers =
            ["domain", "application", "infrastructure", "records"].map(|layer| format!("domains::{domain}::{layer}"));
        let application = ["app.rs", "routes"].into_iter().flat_map(sources).collect();
        forbid(
            "the application uses the domain's public contract",
            application,
            &layers.each_ref().map(String::as_str),
        );
    }
}

#[test]
fn handlers_neither_query_nor_run_transactions() {
    for domain in domains() {
        forbid(
            "delivery parses, calls a service and answers",
            sources(&format!("domains/{domain}/delivery")),
            &[
                "infrastructure::",
                "db::transaction",
                "::query()",
                "first_where",
                "create!(",
                "update!(",
                ".filter(Employee",
            ],
        );
    }
}

/// Employee records are written in one place, so that a rule added there holds everywhere.
#[test]
fn only_the_repository_writes_employees() {
    for domain in domains() {
        let outside: Vec<(String, String)> = sources(&format!("domains/{domain}"))
            .into_iter()
            .filter(|(name, _)| !name.contains("/infrastructure/"))
            .collect();
        forbid(
            "employee writes go through the repository",
            outside,
            &["create!(Employee {", "update!(employee ", "update!(Employee::"],
        );
    }
}

#[test]
fn a_domain_reaches_another_only_through_its_root() {
    for domain in domains() {
        for other in domains().into_iter().filter(|other| *other != domain) {
            let layers = ["domain", "application", "delivery", "infrastructure"]
                .map(|layer| format!("domains::{other}::{layer}"));
            forbid(
                "domains talk through their public contract",
                sources(&format!("domains/{domain}")),
                &layers.each_ref().map(String::as_str),
            );
        }
    }
}

#[test]
fn the_horizontal_folders_are_gone() {
    assert!(!domains().is_empty(), "there is no domain yet");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for old in [
        "account.rs",
        "actions",
        "http",
        "jobs.rs",
        "models",
        "tenancy.rs",
        "testing.rs",
    ] {
        assert!(!src.join(old).exists(), "src/{old} is still there");
    }
}

/// A repository port is told whose rows it works on by a `TenantScope`, made from a verified tenant,
/// never by a bare number that could have come from a request.
#[test]
fn repository_ports_take_a_tenant_scope() {
    for domain in domains() {
        forbid(
            "repository ports take the verified tenant",
            sources(&format!("domains/{domain}/domain")),
            &["(&self, tenant_id: u64", "\n        tenant_id: u64,"],
        );
    }
}

/// A use case is given its ports, so that it can be run against fakes.
#[test]
fn use_cases_are_handed_their_ports() {
    let with_use_cases: Vec<(String, Vec<(String, String)>)> = domains()
        .into_iter()
        .map(|domain| {
            let services = sources(&format!("domains/{domain}/application/services"));
            (domain, services)
        })
        .filter(|(_, services)| !services.is_empty())
        .collect();
    assert!(!with_use_cases.is_empty(), "there is no use case to check");
    for (_, services) in with_use_cases {
        // `ports.accounts()` is asking what was handed in; a bare `accounts()` is wiring its own.
        let own: Vec<(String, String)> = services
            .iter()
            .map(|(name, code)| (name.clone(), code.replace(".accounts()", "").replace(".platform()", "")))
            .collect();
        forbid(
            "application services do not wire themselves",
            own,
            &["repository()", "accounts()", "platform()", "ports()", "audit::record"],
        );
    }
}

#[test]
fn use_cases_know_nothing_of_the_orm_sessions_or_the_sso_client() {
    for domain in domains() {
        forbid(
            "application services leave framework rows and sessions to adapters",
            sources(&format!("domains/{domain}/application")),
            &[
                "find_or_fail",
                "first_where",
                "create!(",
                "update!(",
                "laravel::session",
                "laravel::http",
                "sso_sas",
            ],
        );
    }
}

/// The domain speaks of its own values, not of the framework's rows.
#[test]
fn domain_rules_know_no_framework_models() {
    for domain in domains() {
        forbid(
            "domain rules use domain values",
            sources(&format!("domains/{domain}/domain")),
            &["shared::auth"],
        );
    }
}

/// The first cycle among `graph`'s edges, as the names along it.
fn cycle(graph: &BTreeMap<String, Vec<String>>) -> Option<Vec<String>> {
    fn visit(
        node: &str,
        graph: &BTreeMap<String, Vec<String>>,
        path: &mut Vec<String>,
        done: &mut BTreeSet<String>,
    ) -> Option<Vec<String>> {
        if let Some(at) = path.iter().position(|seen| seen == node) {
            return Some(path[at..].to_vec());
        }
        if done.contains(node) {
            return None;
        }
        path.push(node.to_owned());
        for next in graph.get(node).into_iter().flatten() {
            if let Some(found) = visit(next, graph, path, done) {
                return Some(found);
            }
        }
        path.pop();
        done.insert(node.to_owned());

        None
    }

    let mut done = BTreeSet::new();
    graph
        .keys()
        .find_map(|node| visit(node, graph, &mut Vec::new(), &mut done))
}

#[test]
fn a_cycle_between_domains_is_found() {
    let graph = |edges: &[(&str, &str)]| {
        let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (from, to) in edges {
            graph.entry((*from).to_owned()).or_default().push((*to).to_owned());
        }
        graph
    };

    assert_eq!(cycle(&graph(&[("leave", "employees"), ("payroll", "leave")])), None);
    assert_eq!(
        cycle(&graph(&[
            ("employees", "leave"),
            ("leave", "payroll"),
            ("payroll", "employees")
        ])),
        Some(vec!["employees".to_owned(), "leave".to_owned(), "payroll".to_owned()])
    );
}

#[test]
fn domains_do_not_depend_on_each_other_in_a_circle() {
    let names = domains();
    let graph = names
        .iter()
        .map(|domain| {
            let code: String = sources(&format!("domains/{domain}"))
                .into_iter()
                .map(|(_, code)| code)
                .collect();
            let uses = names
                .iter()
                .filter(|other| *other != domain && code.contains(&format!("domains::{other}")))
                .cloned()
                .collect();
            (domain.clone(), uses)
        })
        .collect();

    assert_eq!(cycle(&graph), None, "domains depend on each other in a circle");
}
