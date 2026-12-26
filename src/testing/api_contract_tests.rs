//! Every route other systems call is written in the API contract, so whoever builds against it (the
//! mobile application among them) finds it there.

const ROUTES: &str = include_str!("../routes/api.rs");
const CONTRACT: &str = include_str!("../../docs/03_API_Specifications/openapi_hrms_core.yaml");
const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

/// The path with its parameters unnamed: the two files need not call them alike.
fn unnamed(path: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for one in path.chars() {
        match one {
            '{' => {
                inside = true;
                out.push_str("{}");
            }
            '}' => inside = false,
            _ if !inside => out.push(one),
            _ => {}
        }
    }

    out
}

fn routed(shape: fn(&str) -> String) -> Vec<String> {
    let mut routed = Vec::new();
    for method in METHODS {
        for call in ROUTES.split(&format!("route.{method}(")).skip(1) {
            let path = call.split('"').nth(1).expect("a path");
            // Machines call the root with addresses their maker fixed, `.aspx` ones being the same.
            let path = path.strip_prefix("/v1/hrms").unwrap_or_else(|| {
                assert!(path.starts_with("/iclock/"), "not an API path: {path}");
                path.trim_end_matches(".aspx")
            });
            routed.push(format!("{method} {}", shape(path)));
        }
    }

    routed
}

fn named(path: &str) -> String {
    path.to_owned()
}

/// What the contract writes, with the operations marked `x-routed: false` left out: a draft nothing serves.
fn documented(shape: fn(&str) -> String) -> Vec<String> {
    let mut documented: Vec<(String, bool)> = Vec::new();
    let mut path = String::new();
    for line in CONTRACT.lines() {
        if let Some(address) = line.strip_prefix("    /").and_then(|line| line.strip_suffix(':')) {
            path = shape(&format!("/{address}"));
        } else if let Some(method) = line.strip_prefix("        ").and_then(|line| line.strip_suffix(':'))
            && METHODS.contains(&method)
        {
            documented.push((format!("{method} {path}"), true));
        } else if line.trim() == "x-routed: false"
            && let Some(last) = documented.last_mut()
        {
            last.1 = false;
        }
    }

    documented
        .into_iter()
        .filter(|(_, served)| *served)
        .map(|(call, _)| call)
        .collect()
}

#[test]
fn every_routed_call_is_in_the_contract() {
    let routed = routed(unnamed);
    let documented = documented(unnamed);
    assert!(routed.len() >= 40, "read too few: {routed:?}");

    let missing: Vec<&String> = routed.iter().filter(|one| !documented.contains(one)).collect();
    assert!(missing.is_empty(), "not in openapi_hrms_core.yaml: {missing:#?}");
}

/// The parameters of an address are called in the contract what the router calls them, so that whoever
/// builds against one finds the other.
#[test]
fn every_routed_call_names_its_parameters_as_the_contract_does() {
    let documented = documented(named);
    let unlike: Vec<String> = routed(named)
        .into_iter()
        .filter(|one| !documented.contains(one))
        .collect();

    assert!(
        unlike.is_empty(),
        "named otherwise in openapi_hrms_core.yaml: {unlike:#?}"
    );
}

/// What the contract promises, the router serves: an operation nothing serves says `x-routed: false`.
#[test]
fn every_documented_operation_is_routed() {
    let routed = routed(unnamed);
    let promised: Vec<String> = documented(unnamed)
        .into_iter()
        .filter(|one| !routed.contains(one))
        .collect();

    assert!(
        promised.is_empty(),
        "in openapi_hrms_core.yaml, and not routed: {promised:#?}"
    );
}
