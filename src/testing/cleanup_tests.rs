//! What a test run leaves on the database server is gone once the run is, however it ended.

use std::process::Command;
use std::thread;
use std::time::Duration;

use laravel::str;

use super::{clean_up_after, psql, server, tenant_prefix};

fn exists(kind: &str, column: &str, name: &str) -> bool {
    let found = psql(&server(), &format!("SELECT 1 FROM {kind} WHERE {column} = '{name}';")).expect("a query");

    !found.trim().is_empty()
}

fn database(name: &str) -> bool {
    exists("pg_database", "datname", name)
}

fn create(statement: &str) {
    psql(&server(), statement).expect("it is created");
}

#[test]
fn the_databases_and_roles_of_a_run_are_dropped_once_it_ends_and_no_others() {
    // A run that is still going, and one that was killed before it could drop anything.
    let mut run = Command::new("sleep").arg("60").spawn().expect("a process");
    let mut killed = Command::new("true").spawn().expect("a process");
    killed.wait().expect("it ends");
    let own = tenant_prefix(run.id());
    let orphan = tenant_prefix(killed.id());
    let central = format!("janitor_{}", str::random(8).to_lowercase());
    let copies = [central.clone(), format!("{central}_unit_1"), format!("{central}_7")];
    let bystander = format!("{central}_keep");
    let tenants = [format!("{own}_tenant_1"), format!("{orphan}_tenant_1")];
    let role = format!("{own}_t1_hrms");
    for name in copies.iter().chain(&tenants).chain([&bystander]) {
        create(&format!(r#"CREATE DATABASE "{name}";"#));
    }
    create(&format!(r#"CREATE ROLE "{role}";"#));

    let pattern = format!("^{central}(_(unit_)?[0-9]+)?$");
    let mut janitor = clean_up_after(&server(), &pattern, run.id()).expect("the janitor starts");
    thread::sleep(Duration::from_secs(2));
    assert!(database(&copies[1]) && database(&tenants[0]), "the run is still going");

    run.kill().expect("the run is stopped");
    run.wait().expect("it ends");
    janitor.wait().expect("the janitor finishes");

    let kept = database(&bystander);
    psql(&server(), &format!(r#"DROP DATABASE IF EXISTS "{bystander}";"#)).expect("it is dropped");
    for name in copies.iter().chain(&tenants) {
        assert!(!database(name), "`{name}` is left behind");
    }
    assert!(!exists("pg_roles", "rolname", &role), "`{role}` is left behind");
    assert!(kept, "a database that is not a numbered copy was dropped");
}
