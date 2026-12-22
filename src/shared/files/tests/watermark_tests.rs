//! The mark a file carries to the one person it was made for.

use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::shared::files::spreadsheet::read_rows;
use crate::shared::files::watermark::{self, Mark};

fn mark() -> Mark {
    Mark {
        name: "Sari Dewi".to_owned(),
        email: "sari@example.test".to_owned(),
        at: "14-12-2026 10:00 WIB".to_owned(),
        purpose: "Rapat direksi".to_owned(),
        run_id: "11111111-2222-3333-4444-555555555555".to_owned(),
        token: "0123456789abcdef0123456789abcdef".to_owned(),
    }
}

fn rows() -> Vec<Vec<String>> {
    vec![
        vec!["number".to_owned(), "name".to_owned(), "gross".to_owned()],
        vec!["E-1".to_owned(), "Dewi Lestari".to_owned(), "100".to_owned()],
        vec!["E-2".to_owned(), "Eko Prasetyo".to_owned(), "200".to_owned()],
    ]
}

fn part(bytes: &[u8], name: &str) -> Option<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut file = archive.by_name(name).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();

    Some(text)
}

#[test]
fn the_line_names_who_when_what_for_which_run_and_the_token() {
    let line = mark().line();

    for must in [
        "RAHASIA",
        "Sari Dewi",
        "sari@example.test",
        "14-12-2026 10:00 WIB",
        "Rapat direksi",
        "11111111-2222-3333-4444-555555555555",
        "0123456789abcdef0123456789abcdef",
    ] {
        assert!(line.contains(must), "{must} is not in {line}");
    }
    assert!(!line.contains('\n'));
}

#[test]
fn what_a_person_typed_cannot_start_a_formula_or_a_new_line_in_the_notice() {
    let nasty = Mark {
        name: "=HYPERLINK(\"http://x\")".to_owned(),
        email: "+x@example.test".to_owned(),
        purpose: "baris satu\nbaris dua".to_owned(),
        ..mark()
    };

    let line = nasty.line();

    assert!(!line.contains('\n') && !line.contains('\r'), "{line}");
    // The notice itself starts with a word; what follows a separator is made safe too.
    assert!(!line.starts_with(['=', '+', '-', '@']), "{line}");
    assert!(line.contains("'=HYPERLINK") || !line.contains(" =HYPERLINK"), "{line}");

    let bytes = watermark::csv(&rows(), &nasty).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let first = text.trim_start_matches('\u{FEFF}').lines().next().unwrap();
    assert!(!first.starts_with(['=', '+', '-', '@']), "{first}");
}

#[test]
fn the_token_is_random_and_made_of_hexadecimal_digits() {
    let one = watermark::token();
    let other = watermark::token();

    assert_eq!(one.len(), 32);
    assert!(one.chars().all(|digit| digit.is_ascii_hexdigit()));
    assert_ne!(one, other);
}

#[test]
fn a_csv_has_the_notice_first_and_as_wide_as_the_rest() {
    let bytes = watermark::csv(&rows(), &mark()).unwrap();

    assert!(bytes.starts_with("\u{FEFF}".as_bytes()));
    let text = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = text.trim_start_matches('\u{FEFF}').lines().collect();
    assert_eq!(lines.len(), 4);
    assert!(lines[0].contains("0123456789abcdef0123456789abcdef"));
    assert!(lines[0].contains("Sari Dewi") && lines[0].contains("Rapat direksi"));
    assert_eq!(lines[1], "number,name,gross");
    assert_eq!(lines[3], "E-2,Eko Prasetyo,200");
    // The same number of cells in every line, which CSV asks for.
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.trim_start_matches('\u{FEFF}').as_bytes());
    for record in reader.records() {
        assert_eq!(record.unwrap().len(), 3);
    }
}

#[test]
fn a_workbook_has_the_notice_over_the_rows_and_the_mark_in_two_more_places() {
    let bytes = watermark::xlsx(&rows(), &mark()).unwrap();

    let read = read_rows(&bytes, "laporan.xlsx").unwrap();
    assert_eq!(read.len(), 4);
    assert!(read[0].cells[0].contains("0123456789abcdef0123456789abcdef"));
    assert_eq!(read[1].cells, ["number", "name", "gross"]);
    // The properties of the document, and a second sheet, say the same.
    let properties = part(&bytes, "docProps/core.xml").expect("document properties");
    assert!(properties.contains("0123456789abcdef0123456789abcdef"), "{properties}");
    let second = part(&bytes, "xl/worksheets/sheet2.xml").expect("a second sheet");
    assert!(!second.is_empty());
    let strings = part(&bytes, "xl/sharedStrings.xml").expect("strings");
    assert!(
        strings.matches("0123456789abcdef0123456789abcdef").count() >= 2,
        "{strings}"
    );
    assert!(strings.contains("11111111-2222-3333-4444-555555555555"));
}

#[test]
fn every_page_of_a_pdf_carries_the_notice() {
    let many: Vec<Vec<String>> = std::iter::once(vec!["number".to_owned(), "name".to_owned()])
        .chain((0..300).map(|n| vec![format!("E-{n}"), format!("Orang {n}")]))
        .collect();

    let bytes = watermark::pdf(&many, &mark());

    let text: String = bytes.iter().map(|byte| *byte as char).collect();
    let pages = text.matches("/Type /Page ").count();
    assert!(pages >= 2, "{pages} pages");
    assert_eq!(text.matches("0123456789abcdef0123456789abcdef").count(), pages);
    assert_eq!(text.matches("11111111-2222-3333-4444-555555555555").count(), pages);
    assert!(text.contains("E-299"));
}
