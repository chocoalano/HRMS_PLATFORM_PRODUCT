//! The plain PDF the application writes.

use crate::shared::files::pdf::{self, Centred, Paper};

fn text(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| *byte as char).collect()
}

#[test]
fn every_object_is_where_the_table_says_it_is() {
    let bytes = pdf::document(Paper::Portrait, &[], &["Halo (dunia) \\ selesai".to_owned()]);
    let pdf = text(&bytes);

    assert!(pdf.starts_with("%PDF-1.4\n") && pdf.ends_with("%%EOF\n"));
    assert!(pdf.contains(r"(Halo \(dunia\) \\ selesai) Tj"));
    let start: usize = pdf
        .rsplit("startxref\n")
        .next()
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(pdf[start..].starts_with("xref\n"));
    for (number, line) in pdf[start..]
        .lines()
        .skip(3)
        .take_while(|line| line.ends_with(" n "))
        .enumerate()
    {
        let offset: usize = line[..10].parse().unwrap();
        assert!(
            pdf[offset..].starts_with(&format!("{} 0 obj", number + 1)),
            "object {}",
            number + 1
        );
    }
}

#[test]
fn long_text_wraps_on_words_and_pages_break() {
    assert_eq!(pdf::wrap("satu dua tiga", 8), ["satu dua", "tiga"]);
    assert_eq!(pdf::wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
    assert_eq!(pdf::wrap("a\n\nb", 4), ["a", "", "b"]);

    let lines: Vec<String> = (0..200).map(|line| format!("baris {line}")).collect();
    let bytes = pdf::document(Paper::Landscape, &["judul".to_owned()], &lines);
    let pdf = text(&bytes);
    let pages = pdf.matches("/Type /Page ").count();

    assert!(pages > 1);
    assert_eq!(pdf.matches("(judul) Tj").count(), pages);
    assert!(pdf.contains("(baris 199) Tj"));
}

#[test]
fn a_table_keeps_every_value_however_narrow_the_page() {
    let rows = vec![
        vec!["nomor".to_owned(), "alamat".to_owned()],
        vec!["E-1".to_owned(), "Jalan yang sangat panjang sekali".to_owned()],
    ];

    let (head, body) = pdf::table(&rows, 20);
    let lines: Vec<String> = head.into_iter().chain(body).collect();

    assert!(lines.iter().all(|line| line.chars().count() <= 20), "{lines:?}");
    let together = lines.join(" ");
    for word in ["E-1", "Jalan", "panjang", "sekali"] {
        assert!(together.contains(word), "{word}: {lines:?}");
    }
}

#[test]
fn a_framed_sheet_is_one_page_with_every_line_in_the_middle() {
    let line = |value: &str, size: f32, bold: bool| Centred {
        text: value.to_owned(),
        size,
        bold,
        space: 8.0,
    };
    let long = "Keselamatan dan Kesehatan Kerja untuk Seluruh Karyawan Lapangan di Semua Cabang".to_owned();
    let bytes = pdf::framed(
        Paper::Landscape,
        &[
            line("SERTIFIKAT", 30.0, true),
            line("Budi (Santoso)", 22.0, false),
            line(&long, 18.0, true),
        ],
    );
    let pdf = text(&bytes);

    assert!(pdf.starts_with("%PDF-1.4\n") && pdf.ends_with("%%EOF\n"));
    assert!(pdf.contains("/Count 1") && pdf.contains("/BaseFont /Courier-Bold"));
    assert!(pdf.contains(r"(Budi \(Santoso\)) Tj"));
    // Ten characters of 18 points each, in the middle of 842 points.
    assert!(pdf.contains("/F2 30 Tf 331.0 "), "{pdf}");
    // A title wider than the frame goes on to the next line.
    assert!(!pdf.contains(&format!("({long}) Tj")) && pdf.contains("Cabang) Tj"));
    let start: usize = pdf
        .rsplit("startxref\n")
        .next()
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    for (number, offset) in pdf[start..]
        .lines()
        .skip(3)
        .take_while(|line| line.ends_with(" n "))
        .enumerate()
    {
        let offset: usize = offset[..10].parse().unwrap();
        assert!(pdf[offset..].starts_with(&format!("{} 0 obj", number + 1)));
    }
}
