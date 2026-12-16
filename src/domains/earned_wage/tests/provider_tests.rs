//! The provider called on `http_v1`: signed so that it can be checked, never redirected, never
//! reached inside the platform's own network in production, and never quoted in what is kept.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use laravel::testing::prelude::*;
use serde_json::Value;

use crate::domains::earned_wage::application::ports::Provider;
use crate::domains::earned_wage::domain::provider::{
    ERROR_FORBIDDEN, ERROR_REFUSED, ERROR_SANDBOX, ERROR_SETUP, ERROR_UNREADABLE,
};
use crate::domains::earned_wage::infrastructure::providers::Providers;
use crate::domains::earned_wage::{Checked, Disbursed, Disbursement, ProviderKind, ProviderTarget, Sandbox};
use crate::domains::integrations::signature;
use crate::testing::fixtures::create;

const SECRET: &str = "rahasia-penyedia-sangat-rahasia-01";

fn answer(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// A server on the loopback that answers each connection with `answer`, counts the connections and
/// keeps what it was sent.
fn serve(answer: String) -> (u16, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (counted, kept) = (hits.clone(), heard.clone());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            let mut buffer = [0u8; 8192];
            let read = stream.read(&mut buffer).unwrap_or(0);
            kept.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buffer[..read]).into_owned());
            counted.fetch_add(1, Ordering::SeqCst);
            stream.write_all(answer.as_bytes()).ok();
        }
    });

    (port, hits, heard)
}

fn target(url: &str) -> ProviderTarget {
    ProviderTarget {
        kind: ProviderKind::HttpV1,
        url: Some(url.to_owned()),
        secret: Some(SECRET.to_owned()),
        sandbox: Sandbox::Paid,
    }
}

fn payment() -> Disbursement {
    Disbursement {
        reference: "7d2f6a52-8d0e-4c1b-9a57-3e0d1b7a4c11".to_owned(),
        amount: 750_000,
        employee_number: "E-1".to_owned(),
        employee_name: "Budi Santoso".to_owned(),
    }
}

/// The header of a request the server heard, and its body.
fn parts(heard: &str) -> (String, &str) {
    let (head, body) = heard.split_once("\r\n\r\n").unwrap_or((heard, ""));

    (head.to_lowercase(), body)
}

fn header<'a>(head: &'a str, name: &str) -> &'a str {
    head.lines()
        .find_map(|line| line.strip_prefix(&format!("{name}: ")))
        .unwrap_or_else(|| panic!("no {name} in {head}"))
}

#[laravel::test(app = create)]
async fn a_payment_is_signed_under_its_reference_and_the_signature_fails_if_the_body_is_changed(app: Application) {
    drop(app);
    let paid = r#"{"contract":"hrms.earned_wage.provider.v1","status":"paid","provider_reference":"PRV-77"}"#;
    let (port, hits, heard) = serve(answer("200 OK", paid));

    let done = Providers { strict: false }
        .create(&target(&format!("http://127.0.0.1:{port}/ewa")), &payment())
        .await;

    assert_eq!(
        done,
        Disbursed::Paid {
            provider_reference: Some("PRV-77".to_owned())
        }
    );
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    let heard = heard.lock().unwrap()[0].clone();
    let (head, body) = parts(&heard);
    assert!(head.starts_with("post /ewa "), "{head}");
    assert_eq!(header(&head, "idempotency-key"), payment().reference);
    assert_eq!(header(&head, "x-hrms-event"), "hrms.earned_wage.disbursement.v1");
    let timestamp = header(&head, "x-hrms-timestamp");
    let given = header(&head, "x-hrms-signature");
    assert_eq!(given, signature(SECRET, timestamp, body.as_bytes()));
    assert_ne!(
        given,
        signature(SECRET, timestamp, format!("{body} ").as_bytes()),
        "an altered body"
    );
    assert_ne!(
        given,
        signature("rahasia-yang-lain-sekali-lagi-ya", timestamp, body.as_bytes())
    );
    let sent: Value = serde_json::from_str(body).unwrap();
    assert_eq!(sent["contract"], "hrms.earned_wage.provider.v1");
    assert_eq!(sent["action"], "create");
    assert_eq!(sent["reference"], payment().reference);
    assert_eq!(
        (sent["amount"].as_i64(), sent["currency"].as_str()),
        (Some(750_000), Some("IDR"))
    );
    assert_eq!(sent["employee"]["number"], "E-1");
    // The secret is never in what is sent.
    assert!(!heard.contains(SECRET));
}

#[laravel::test(app = create)]
async fn asking_after_a_payment_is_signed_too_and_says_where_the_payment_stands(app: Application) {
    drop(app);
    let pending = r#"{"contract":"hrms.earned_wage.provider.v1","status":"pending"}"#;
    let (port, _, heard) = serve(answer("200 OK", pending));

    let checked = Providers { strict: false }
        .status(&target(&format!("http://127.0.0.1:{port}/ewa")), &payment().reference)
        .await;

    assert_eq!(checked, Checked::Pending);
    let heard = heard.lock().unwrap()[0].clone();
    let (head, body) = parts(&heard);
    assert_eq!(header(&head, "x-hrms-event"), "hrms.earned_wage.status.v1");
    assert_eq!(
        header(&head, "x-hrms-signature"),
        signature(SECRET, header(&head, "x-hrms-timestamp"), body.as_bytes())
    );
    assert_eq!(serde_json::from_str::<Value>(body).unwrap()["action"], "status");
}

#[laravel::test(app = create)]
async fn a_redirect_is_not_followed_so_the_signed_body_goes_nowhere_else(app: Application) {
    drop(app);
    let (elsewhere, elsewhere_hits, _) = serve(answer("200 OK", "{}"));
    let (port, hits, _) = serve(format!(
        "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:{elsewhere}/ambil\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
    ));

    let done = Providers { strict: false }
        .create(&target(&format!("http://127.0.0.1:{port}/ewa")), &payment())
        .await;

    // Not known whether it went: the provider is asked after, never told again.
    assert!(matches!(done, Disbursed::Unknown(_)), "{done:?}");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(elsewhere_hits.load(Ordering::SeqCst), 0);
}

#[laravel::test(app = create)]
async fn in_production_an_address_inside_the_platforms_network_is_never_called(app: Application) {
    drop(app);
    let (port, hits, _) = serve(answer("200 OK", "{}"));
    for url in [
        format!("http://127.0.0.1:{port}/ewa"),
        format!("http://localhost:{port}/ewa"),
        "http://169.254.169.254/latest/meta-data".to_owned(),
        "http://[::1]/ewa".to_owned(),
        "http://10.0.0.5/ewa".to_owned(),
    ] {
        let done = Providers { strict: true }.create(&target(&url), &payment()).await;
        assert_eq!(done, Disbursed::Failed(ERROR_FORBIDDEN), "{url}");
        let checked = Providers { strict: true }
            .status(&target(&url), &payment().reference)
            .await;
        assert_eq!(checked, Checked::Unknown(ERROR_FORBIDDEN), "{url}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[laravel::test(app = create)]
async fn only_a_fixed_phrase_is_kept_of_what_the_provider_says(app: Application) {
    drop(app);
    let rude = "rahasia-dari-penyedia: https://penyedia.example.test/dalam?token=abc stack trace";
    for (status, answered) in [
        ("422 Unprocessable Entity", Disbursed::Failed(ERROR_REFUSED)),
        ("500 Internal Server Error", Disbursed::Unknown(ERROR_UNREADABLE)),
        ("200 OK", Disbursed::Unknown(ERROR_UNREADABLE)),
    ] {
        let (port, _, _) = serve(answer(status, rude));
        let done = Providers { strict: false }
            .create(&target(&format!("http://127.0.0.1:{port}/ewa")), &payment())
            .await;
        assert_eq!(done, answered, "{status}");
        let kept = format!("{done:?}");
        assert!(
            !kept.contains("rahasia-dari-penyedia") && !kept.contains("token"),
            "{kept}"
        );
    }
}

#[laravel::test(app = create)]
async fn a_provider_that_is_not_set_up_fails_without_calling_anything_and_the_sandbox_answers_by_itself(
    app: Application,
) {
    drop(app);
    let unset = ProviderTarget {
        url: None,
        ..target("")
    };
    assert_eq!(
        Providers { strict: false }.create(&unset, &payment()).await,
        Disbursed::Failed(ERROR_SETUP)
    );

    let sandbox = |outcome| ProviderTarget {
        kind: ProviderKind::Sandbox,
        url: None,
        secret: None,
        sandbox: outcome,
    };
    let provider = Providers { strict: true };
    assert!(matches!(
        provider.create(&sandbox(Sandbox::Paid), &payment()).await,
        Disbursed::Paid { .. }
    ));
    assert_eq!(
        provider.create(&sandbox(Sandbox::Failed), &payment()).await,
        Disbursed::Failed(ERROR_SANDBOX)
    );
    assert!(matches!(
        provider.create(&sandbox(Sandbox::Unknown), &payment()).await,
        Disbursed::Unknown(_)
    ));
}

#[test]
fn a_target_cannot_be_printed_with_its_secret() {
    let printed = format!("{:?}", target("https://penyedia.example.test/ewa"));

    assert!(
        !printed.contains(SECRET) && !printed.contains("penyedia.example.test"),
        "{printed}"
    );
}
