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

fn routed() -> Vec<String> {
    let mut routed = Vec::new();
    for method in METHODS {
        for call in ROUTES.split(&format!("route.{method}(")).skip(1) {
            let path = call.split('"').nth(1).expect("a path");
            // Machines call the root with addresses their maker fixed, `.aspx` ones being the same.
            let path = path.strip_prefix("/v1/hrms").unwrap_or_else(|| {
                assert!(path.starts_with("/iclock/"), "not an API path: {path}");
                path.trim_end_matches(".aspx")
            });
            routed.push(format!("{method} {}", unnamed(path)));
        }
    }

    routed
}

fn documented() -> Vec<String> {
    let mut documented = Vec::new();
    let mut path = String::new();
    for line in CONTRACT.lines() {
        if let Some(named) = line.strip_prefix("    /").and_then(|line| line.strip_suffix(':')) {
            path = unnamed(&format!("/{named}"));
        } else if let Some(method) = line.strip_prefix("        ").and_then(|line| line.strip_suffix(':'))
            && METHODS.contains(&method)
        {
            documented.push(format!("{method} {path}"));
        }
    }

    documented
}

#[test]
fn every_routed_call_is_in_the_contract() {
    let routed = routed();
    let documented = documented();
    assert!(routed.len() >= 40, "read too few: {routed:?}");

    let missing: Vec<&String> = routed.iter().filter(|one| !documented.contains(one)).collect();
    assert!(missing.is_empty(), "not in openapi_hrms_core.yaml: {missing:#?}");
}
