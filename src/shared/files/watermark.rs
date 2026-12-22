//! The mark a file carries when it leaves for one person: who took it, when, what for, from which run,
//! and a token that is also kept in the database, so that a file found elsewhere is traced to the one
//! download. A mark is no lock: it says whose the copy was, and does not stop it being copied.

use rust_xlsxwriter::{DocProperties, Workbook};

use super::pdf::{self, Paper};
use super::spreadsheet::{csv_bytes, safe_cell};

/// What is printed on the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub name: String,
    pub email: String,
    /// The moment as the company reads it, with its zone.
    pub at: String,
    pub purpose: String,
    pub run_id: String,
    pub token: String,
}

/// What a person typed, on one line and made safe where a spreadsheet would run it.
fn typed(text: &str) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");

    safe_cell(&one_line)
}

impl Mark {
    /// The notice, in one line, as a spreadsheet may open it.
    pub fn line(&self) -> String {
        format!(
            "RAHASIA. Diekspor oleh {} ({}) pada {}. Keperluan: {}. Run: {}. Tanda: {}",
            typed(&self.name),
            typed(&self.email),
            typed(&self.at),
            typed(&self.purpose),
            typed(&self.run_id),
            typed(&self.token),
        )
    }

    /// The same, a fact to a line.
    fn facts(&self) -> [(&'static str, String); 6] {
        [
            ("Diekspor oleh", typed(&self.name)),
            ("Surel", typed(&self.email)),
            ("Waktu", typed(&self.at)),
            ("Keperluan", typed(&self.purpose)),
            ("Run", typed(&self.run_id)),
            ("Tanda", typed(&self.token)),
        ]
    }
}

/// A new token: random, and nothing but hexadecimal digits.
pub fn token() -> String {
    laravel::str::uuid().to_string().replace('-', "")
}

/// The rows as CSV, the notice in the first cell of a first line as wide as the rest.
pub fn csv(rows: &[Vec<String>], mark: &Mark) -> laravel::Result<Vec<u8>> {
    let width = rows.iter().map(Vec::len).max().unwrap_or_default().max(1);
    let mut notice = vec![String::new(); width];
    notice[0] = mark.line();
    let mut lines = vec![notice];
    lines.extend(rows.iter().cloned());

    csv_bytes(&lines)
}

fn failed(error: impl std::fmt::Display) -> laravel::Error {
    laravel::abort_with(500, format!("the spreadsheet could not be written: {error}"))
}

/// The rows as the first sheet of a workbook under the notice; a second sheet and the properties of
/// the document carry the mark too.
pub fn xlsx(rows: &[Vec<String>], mark: &Mark) -> laravel::Result<Vec<u8>> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, mark.line()).map_err(failed)?;
    for (row, cells) in rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            let (row, column) = (
                u32::try_from(row + 1).map_err(failed)?,
                u16::try_from(column).map_err(failed)?,
            );
            sheet.write_string(row, column, cell).map_err(failed)?;
        }
    }
    let about = workbook.add_worksheet();
    about.set_name("Tanda").map_err(failed)?;
    for (row, (name, value)) in mark.facts().iter().enumerate() {
        let row = u32::try_from(row).map_err(failed)?;
        about.write_string(row, 0, *name).map_err(failed)?;
        about.write_string(row, 1, value).map_err(failed)?;
    }
    let properties = DocProperties::new()
        .set_title("Ekspor laporan")
        .set_keywords(typed(&mark.token))
        .set_comment(mark.line());
    workbook.set_properties(&properties);

    workbook.save_to_buffer().map_err(failed)
}

/// The rows as a PDF with the notice at the head of every page.
pub fn pdf(rows: &[Vec<String>], mark: &Mark) -> Vec<u8> {
    let paper = Paper::Landscape;
    let (head, body) = pdf::table(rows, paper.width());
    let mut heading = vec![mark.line(), String::new()];
    heading.extend(head);

    pdf::document(paper, &heading, &body)
}
