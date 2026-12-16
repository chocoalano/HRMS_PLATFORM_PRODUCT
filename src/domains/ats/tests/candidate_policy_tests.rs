//! The rules on candidates, without a database.

use std::io::{Cursor, Write as _};

use laravel::time::civil::Date;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::domains::ats::{
    CandidateDetails, CandidateRefusal, CandidateSource, ConsentTerm, FileType, Identity, Match, consent_covers,
    consent_expiry, download_name, duplicate_of, file_type, normalize_email, normalize_phone, prepare,
};

fn date(text: &str) -> Date {
    text.parse().unwrap()
}

#[test]
fn an_email_is_lowercased_and_rid_of_spaces_or_refused() {
    for (raw, expected) in [
        ("Siti@Contoh.co.id", Some("siti@contoh.co.id")),
        ("  siti @contoh.com ", Some("siti@contoh.com")),
        ("SITI.A+kerja@SUB.contoh.com", Some("siti.a+kerja@sub.contoh.com")),
        ("siti", None),
        ("siti@contoh", None),
        ("siti@@contoh.com", None),
        ("@contoh.com", None),
        ("siti@.com", None),
        ("siti@contoh.", None),
        ("siti@contoh..com", None),
        ("", None),
    ] {
        assert_eq!(normalize_email(raw).as_deref(), expected, "{raw:?}");
    }
}

#[test]
fn a_phone_number_is_written_one_way_or_refused() {
    for (raw, expected) in [
        ("081234567890", Some("6281234567890")),
        ("0812-3456-7890", Some("6281234567890")),
        ("+62 812-3456-7890", Some("6281234567890")),
        ("62812 3456 7890", Some("6281234567890")),
        ("(0812) 3456.7890", Some("6281234567890")),
        ("+62 0812 3456 7890", Some("6281234567890")),
        ("006281234567890", Some("6281234567890")),
        // A spreadsheet that took the number for a number drops the leading zero.
        ("81234567890", Some("6281234567890")),
        // Another country keeps its own code.
        ("+65 9123 4567", Some("6591234567")),
        ("021 555 1234", Some("62215551234")),
        ("12345", None),
        ("0812345", None),
        ("6281234567890123", None),
        ("0812abc4567", None),
        ("0812+34567890", None),
        ("", None),
    ] {
        assert_eq!(normalize_phone(raw).as_deref(), expected, "{raw:?}");
    }
}

fn identity(name: &str, email: Option<&str>, phone: Option<&str>, born: Option<&str>) -> Identity {
    Identity {
        name: name.to_owned(),
        email: email.and_then(normalize_email),
        phone: phone.and_then(normalize_phone),
        birth_date: born.map(date),
    }
}

#[test]
fn the_same_person_is_told_by_email_then_phone_then_name_and_birth_date() {
    let kept = identity(
        "Siti Aminah",
        Some("siti@contoh.com"),
        Some("081234567890"),
        Some("1998-05-04"),
    );
    for (new, expected) in [
        (
            identity("Lain", Some("SITI@Contoh.com"), None, None),
            Some(Match::Email),
        ),
        (
            identity("Lain", Some("lain@contoh.com"), Some("+62812 3456 7890"), None),
            Some(Match::Phone),
        ),
        (
            identity("  siti   AMINAH ", Some("lain@contoh.com"), None, Some("1998-05-04")),
            Some(Match::NameAndBirth),
        ),
        (identity("Siti Aminah", Some("lain@contoh.com"), None, None), None),
        (
            identity("Siti Aminah", Some("lain@contoh.com"), None, Some("1998-05-05")),
            None,
        ),
        (identity("Lain", None, Some("081200000000"), Some("1998-05-04")), None),
    ] {
        assert_eq!(duplicate_of(&new, &kept), expected, "{new:?}");
    }
    // Two records that both lack a contact do not match on the lack of it.
    let bare = identity("A", Some("a@contoh.com"), None, None);
    assert_eq!(
        duplicate_of(&identity("B", None, Some("081234567890"), None), &bare),
        None
    );
}

#[test]
fn consent_holds_for_twelve_months_from_the_day_it_was_obtained() {
    assert_eq!(consent_expiry(date("2026-12-14")), date("2027-12-14"));
    assert_eq!(consent_expiry(date("2028-02-29")), date("2029-02-28"));

    let term = ConsentTerm {
        obtained_on: date("2026-12-14"),
        expires_on: date("2027-12-14"),
    };
    for (today, expected) in [
        ("2026-12-13", false),
        ("2026-12-14", true),
        ("2027-12-14", true),
        ("2027-12-15", false),
    ] {
        assert_eq!(consent_covers(&term, date(today)), expected, "{today}");
    }
}

fn zipped(names: &[&str]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for name in names {
        writer.start_file(*name, SimpleFileOptions::default()).unwrap();
        writer.write_all(b"<xml/>").unwrap();
    }

    writer.finish().unwrap().into_inner()
}

const DOCX: [&str; 2] = ["[Content_Types].xml", "word/document.xml"];

#[test]
fn what_a_file_is_comes_from_its_content_alone() {
    assert_eq!(file_type(b"%PDF-1.7\n...\n%%EOF"), Some(FileType::Pdf));
    assert_eq!(file_type(&zipped(&DOCX)), Some(FileType::Docx));
    assert_eq!(file_type(b"\x89PNG\r\n\x1a\nrest"), Some(FileType::Png));
    assert_eq!(file_type(b"\xFF\xD8\xFF\xE0rest"), Some(FileType::Jpeg));

    for wrong in [
        b"<!DOCTYPE html><script>alert(1)</script>".to_vec(),
        b"  %PDF-1.7".to_vec(),
        b"MZ\x90\x00".to_vec(),
        b"PK\x03\x04 not really a zip".to_vec(),
        Vec::new(),
        // A spreadsheet, or any other zip, is not a document.
        zipped(&["[Content_Types].xml", "xl/workbook.xml"]),
        zipped(&["index.html"]),
        // Macros are not taken in a CV.
        zipped(&["[Content_Types].xml", "word/document.xml", "word/vbaProject.bin"]),
    ] {
        assert_eq!(file_type(&wrong), None, "{:?}", &wrong[..wrong.len().min(12)]);
    }
}

#[test]
fn a_download_name_keeps_nothing_dangerous_of_the_uploaded_one() {
    for (uploaded, expected) in [
        ("CV Siti Aminah.pdf", "CV Siti Aminah.pdf"),
        ("../../etc/passwd", "passwd.pdf"),
        ("C:\\Users\\a\\cv.final.PDF", "cv.final.pdf"),
        ("cv.html", "cv.pdf"),
        ("cv\r\nSet-Cookie: a=\"b\";.pdf", "cvSet-Cookie a=b.pdf"),
        (".pdf", "cv.pdf"),
        ("", "cv.pdf"),
    ] {
        assert_eq!(download_name(uploaded, FileType::Pdf, "cv"), expected, "{uploaded:?}");
    }
    let long = format!("{}.docx", "a".repeat(400));
    assert_eq!(download_name(&long, FileType::Docx, "cv").chars().count(), 100 + 5);
}

fn details() -> CandidateDetails {
    CandidateDetails {
        full_name: "  Siti   Aminah ".to_owned(),
        email: Some(" Siti@Contoh.com ".to_owned()),
        phone: Some("0812-3456-7890".to_owned()),
        birth_date: Some(date("1998-05-04")),
        source: CandidateSource::JobBoard,
        source_note: " Lowongan  ".to_owned(),
    }
}

#[test]
fn what_is_kept_of_a_candidate_is_normalised() {
    let kept = prepare(details(), date("2026-12-14")).unwrap();

    assert_eq!(kept.full_name, "Siti Aminah");
    assert_eq!(kept.email.as_deref(), Some("siti@contoh.com"));
    assert_eq!(kept.phone.as_deref(), Some("6281234567890"));
    assert_eq!(kept.source_note, "Lowongan");
}

#[test]
fn a_candidate_needs_a_name_and_a_way_to_be_reached() {
    type Change = fn(&mut CandidateDetails);
    let today = date("2026-12-14");
    let refused: [(Change, CandidateRefusal); 9] = [
        (|d| d.full_name = "   ".to_owned(), CandidateRefusal::BadName),
        (|d| d.full_name = "a".repeat(151), CandidateRefusal::BadName),
        // A name a spreadsheet would run.
        (|d| d.full_name = "=HYPERLINK(1)".to_owned(), CandidateRefusal::BadName),
        (|d| d.email = Some("siti".to_owned()), CandidateRefusal::BadEmail),
        (|d| d.phone = Some("123".to_owned()), CandidateRefusal::BadPhone),
        (
            |d| {
                d.email = Some("  ".to_owned());
                d.phone = None;
            },
            CandidateRefusal::NoContact,
        ),
        (
            |d| d.birth_date = Some("2026-12-14".parse().unwrap()),
            CandidateRefusal::BadBirthDate,
        ),
        (
            |d| d.birth_date = Some("1899-12-31".parse().unwrap()),
            CandidateRefusal::BadBirthDate,
        ),
        (|d| d.source_note = "a".repeat(301), CandidateRefusal::BadSourceNote),
    ];
    for (change, refusal) in refused {
        let mut asked = details();
        change(&mut asked);
        assert_eq!(prepare(asked, today).map(|_| ()), Err(refusal));
    }

    // Either way of reaching them will do.
    let mut phone_only = details();
    phone_only.email = None;
    assert!(prepare(phone_only, today).is_ok());
}
