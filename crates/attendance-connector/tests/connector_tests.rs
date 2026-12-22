//! The connector against real files, a real SQLite source and a stand-in for the server.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use attendance_connector::buffer::{Buffer, Counts};
use attendance_connector::config::Config;
use attendance_connector::send::{self, Outcome};
use attendance_connector::{Tap, agent, source};
use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use sqlx::Connection;
use tempfile::TempDir;

const SECRET: &str = "kunci-mesin";

fn config(folder: &TempDir, server: &str, source: &str) -> Config {
    let buffer = folder.path().join("buffer.db");

    Config::parse(&format!(
        "server = \"{server}\"\ntenant = \"perusahaan\"\nmachine_id = 3\nsecret = \"{SECRET}\"\n\
         buffer = '{}'\n{source}",
        buffer.display()
    ))
    .unwrap()
}

fn folder_source(path: &std::path::Path) -> String {
    format!("[source]\ntype = \"folder\"\npath = '{}'\n", path.display())
}

/// Writes a file and dates it a minute ago, as an export that is finished.
fn export(folder: &TempDir, name: &str, contents: &str) {
    let path = folder.path().join(name);
    std::fs::write(&path, contents).unwrap();
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
}

fn recent(minutes_ago: i64) -> String {
    let at = jiff::Timestamp::now() - jiff::SignedDuration::from_mins(minutes_ago);
    let zone = jiff::tz::offset(7).to_time_zone();

    at.to_zoned(zone).strftime("%Y-%m-%d %H:%M:%S").to_string()
}

/// What the stand-in got: the batch sizes of the requests whose signature held.
type Got = Arc<Mutex<Vec<usize>>>;

async fn serve(status: StatusCode, answer: &'static str) -> (String, Got) {
    let got: Got = Arc::default();
    let seen = got.clone();
    let app = Router::new().route(
        "/api/v1/hrms/attendance/machines/3/punches",
        post(move |headers: HeaderMap, body: String| {
            let seen = seen.clone();
            async move {
                let header = |name: &str| headers[name].to_str().unwrap().to_owned();
                let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
                mac.update(format!("{}.{body}", header("x-hrms-timestamp")).as_bytes());
                let expected: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
                if expected != header("x-hrms-signature") {
                    return (StatusCode::UNAUTHORIZED, "tanda tangan");
                }
                let batch: serde_json::Value = serde_json::from_str(&body).unwrap();
                seen.lock().unwrap().push(batch["punches"].as_array().unwrap().len());

                (status, answer)
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    (address, got)
}

const ALL_TAKEN: &str = r#"{"accepted":1,"duplicate":0,"ignored":0,"rejected":[]}"#;

#[tokio::test]
async fn exported_files_are_read_once_and_again_when_they_change() {
    let folder = TempDir::new().unwrap();
    let config = config(&folder, "http://localhost", &folder_source(folder.path()));
    let buffer = Buffer::open(&config.buffer).await.unwrap();
    // A header, a line of a ZKTeco .dat, a semicolon line, and nonsense.
    export(&folder, "1_attlog.dat", "PIN\tTime\n   12\t2026-12-14 07:55:00\t1\t0\n");
    export(&folder, "sore.csv", "12;2026-12-14 17:05;x\nbukan absen\n");
    export(&folder, "catatan.pdf", "12,2026-12-14 09:00:00\n");

    assert_eq!(source::collect(&config, &buffer).await.unwrap(), 2);
    assert_eq!(source::collect(&config, &buffer).await.unwrap(), 0);
    export(&folder, "sore.csv", "12;2026-12-14 17:05;x\n13;2026-12-14 17:10\n");
    assert_eq!(source::collect(&config, &buffer).await.unwrap(), 1);

    let kept: Vec<Tap> = buffer
        .due(0, 10)
        .await
        .unwrap()
        .into_iter()
        .map(|one| one.tap)
        .collect();
    assert_eq!(
        kept[0],
        Tap {
            pin: "12".to_owned(),
            at: "2026-12-14T07:55:00+07:00".to_owned(),
            direction: String::new(),
        }
    );
    assert_eq!(kept.len(), 3);
}

#[test]
fn a_time_format_with_dots_is_read_whole_and_a_fraction_is_still_dropped() {
    let zone = jiff::tz::offset(7).to_time_zone();
    let read = |line: &str, format| {
        let columns = source::Columns {
            pin: 0,
            time: 1,
            direction: None,
            format,
        };
        let (taps, skipped) = source::read_lines(line, &columns, &zone);

        (taps.into_iter().map(|tap| tap.at).collect::<Vec<_>>(), skipped)
    };
    let eight = (vec!["2026-12-17T08:00:00+07:00".to_owned()], 0);

    assert_eq!(read("12;17.12.2026 08:00", Some("%d.%m.%Y %H:%M")), eight);
    assert_eq!(read("12;17.12.2026 08:00:00.123", Some("%d.%m.%Y %H:%M:%S")), eight);
    assert_eq!(read("12;2026-12-17 08:00:00.123", Some("%Y-%m-%d %H:%M:%S")), eight);
    assert_eq!(read("12;2026-12-17 08:00:00.123", None), eight);
}

#[tokio::test]
async fn a_file_nothing_could_be_read_from_is_read_again_once_the_settings_are_right() {
    let folder = TempDir::new().unwrap();
    let source = folder_source(folder.path());
    let wrong = config(&folder, "http://localhost", &format!("{source}pin_column = 5\n"));
    let buffer = Buffer::open(&wrong.buffer).await.unwrap();
    export(&folder, "log.csv", "12,2026-12-14 07:55:00\n");

    assert_eq!(source::collect(&wrong, &buffer).await.unwrap(), 0);
    let right = config(&folder, "http://localhost", &source);
    assert_eq!(source::collect(&right, &buffer).await.unwrap(), 1);
}

#[tokio::test]
async fn a_file_still_being_written_is_left_for_later() {
    let folder = TempDir::new().unwrap();
    let config = config(&folder, "http://localhost", &folder_source(folder.path()));
    let buffer = Buffer::open(&config.buffer).await.unwrap();
    std::fs::write(folder.path().join("baru.txt"), "12,2026-12-14 07:55:00\n").unwrap();

    assert_eq!(source::collect(&config, &buffer).await.unwrap(), 0);
}

#[tokio::test]
async fn a_database_is_read_from_where_it_was_left() {
    let folder = TempDir::new().unwrap();
    let database = folder.path().join("mesin.db");
    let url = format!("sqlite://{}?mode=rwc", database.display());
    let mut connection = sqlx::sqlite::SqliteConnection::connect(&url).await.unwrap();
    sqlx::query("CREATE TABLE checkinout (userid INTEGER, checktime TEXT, checktype TEXT)")
        .execute(&mut connection)
        .await
        .unwrap();
    let mut insert = async |user: i64, at: String, kind: &str| {
        sqlx::query("INSERT INTO checkinout VALUES (?, ?, ?)")
            .bind(user)
            .bind(at)
            .bind(kind.to_owned())
            .execute(&mut connection)
            .await
            .unwrap();
    };
    insert(12, recent(600), "I").await;
    let last = recent(60);
    insert(12, last.clone(), "O").await;
    let source = format!(
        "[source]\ntype = \"database\"\nurl = 'sqlite://{}'\nquery = \"SELECT userid AS pin, \
         checktime AS at, checktype AS direction FROM checkinout WHERE checktime > ? ORDER BY checktime\"\n",
        database.display()
    );
    let config = config(&folder, "http://localhost", &source);
    let buffer = Buffer::open(&config.buffer).await.unwrap();

    assert_eq!(source::collect(&config, &buffer).await.unwrap(), 2);
    assert_eq!(source::collect(&config, &buffer).await.unwrap(), 0);
    assert_eq!(buffer.note("cursor").await.unwrap(), Some(last));
    // A row that arrives late, but not too late, is still found.
    insert(13, recent(900), "4").await;
    assert_eq!(source::collect(&config, &buffer).await.unwrap(), 1);

    let kept = buffer.due(jiff::Timestamp::now().as_second(), 10).await.unwrap();
    let directions: Vec<&str> = kept.iter().map(|one| one.tap.direction.as_str()).collect();
    assert_eq!(directions, ["", "in", "out"]);
    assert_eq!(kept[0].tap.pin, "13");
}

#[tokio::test]
async fn batches_are_signed_and_no_larger_than_the_server_takes() {
    let folder = TempDir::new().unwrap();
    let (server, got) = serve(StatusCode::OK, ALL_TAKEN).await;
    let config = config(&folder, &server, &folder_source(folder.path()));
    let buffer = Buffer::open(&config.buffer).await.unwrap();
    let taps: Vec<Tap> = (0..1100)
        .map(|number| Tap {
            pin: number.to_string(),
            at: "2026-12-14T07:55:00+07:00".to_owned(),
            direction: String::new(),
        })
        .collect();
    assert_eq!(buffer.add(&taps).await.unwrap(), 1100);

    let delivered = agent::deliver(&send::client().unwrap(), &config, &buffer)
        .await
        .unwrap();

    assert_eq!(delivered.unwrap(), 1100);
    assert_eq!(*got.lock().unwrap(), [500, 500, 100]);
    assert_eq!(buffer.counts().await.unwrap().sent, 1100);
}

#[tokio::test]
async fn nothing_is_lost_when_the_server_is_down_or_refuses() {
    let folder = TempDir::new().unwrap();
    let (down, _) = serve(StatusCode::BAD_GATEWAY, "maaf").await;
    let (wrong_key, _) = serve(StatusCode::UNAUTHORIZED, "tidak").await;
    let source = folder_source(folder.path());
    let buffer = Buffer::open(&config(&folder, &down, &source).buffer).await.unwrap();
    export(&folder, "log.csv", "12,2026-12-14 07:55:00\n");
    source::collect(&config(&folder, &down, &source), &buffer)
        .await
        .unwrap();
    let client = send::client().unwrap();

    let unreachable = agent::deliver(&client, &config(&folder, &down, &source), &buffer)
        .await
        .unwrap();
    assert!(matches!(unreachable, Err(Outcome::Unreachable(_))), "{unreachable:?}");
    let refused = agent::deliver(&client, &config(&folder, &wrong_key, &source), &buffer)
        .await
        .unwrap();
    assert!(matches!(refused, Err(Outcome::Refused(_))), "{refused:?}");
    // Nobody listens here.
    let gone = agent::deliver(&client, &config(&folder, "http://127.0.0.1:1", &source), &buffer)
        .await
        .unwrap();
    assert!(matches!(gone, Err(Outcome::Unreachable(_))), "{gone:?}");

    assert_eq!(
        buffer.counts().await.unwrap(),
        Counts {
            pending: 1,
            sent: 0,
            rejected: 0
        }
    );
}

#[tokio::test]
async fn a_refused_line_is_offered_again_the_next_day() {
    let folder = TempDir::new().unwrap();
    let answer = r#"{"accepted":1,"duplicate":0,"ignored":0,"rejected":[{"line":2,"reason":"PIN belum dikenal"}]}"#;
    let (server, _) = serve(StatusCode::OK, answer).await;
    let source = folder_source(folder.path());
    let config = config(&folder, &server, &source);
    let buffer = Buffer::open(&config.buffer).await.unwrap();
    let at = |minutes| format!("{}+07:00", recent(minutes).replace(' ', "T"));
    let tap = |pin: &str, at: String| Tap {
        pin: pin.to_owned(),
        at,
        direction: String::new(),
    };
    buffer.add(&[tap("12", at(20)), tap("99", at(10))]).await.unwrap();

    let delivered = agent::deliver(&send::client().unwrap(), &config, &buffer)
        .await
        .unwrap();

    assert_eq!(delivered.unwrap(), 1);
    assert_eq!(buffer.reasons().await.unwrap(), [("PIN belum dikenal".to_owned(), 1)]);
    let now = jiff::Timestamp::now().as_second();
    assert!(buffer.due(now, 10).await.unwrap().is_empty());
    assert_eq!(buffer.due(now + 25 * 3600, 10).await.unwrap().len(), 1);
    assert_eq!(buffer.retry_rejected().await.unwrap(), 1);
    assert_eq!(buffer.due(now, 10).await.unwrap().len(), 1);
}

#[test]
fn waits_double_up_to_five_minutes() {
    let seconds: Vec<u64> = [1, 2, 3, 9, 10, 80].map(|one| send::backoff(one).as_secs()).to_vec();

    assert_eq!(seconds, [1, 2, 4, 256, 300, 300]);
}

#[test]
fn a_mistake_in_the_configuration_is_said() {
    let base = "server = \"https://h\"\ntenant = \"t\"\nmachine_id = 1\n";
    let folder = "[source]\ntype = \"folder\"\npath = \"/x\"\n";

    assert!(Config::parse(&format!("{base}{folder}")).is_ok());
    assert!(Config::parse(&format!("{base}utc_offset = \"WIB\"\n{folder}")).is_err());
    assert!(Config::parse(&format!("{base}sever = \"salah\"\n{folder}")).is_err());
}
