use std::fmt;
use std::io::Cursor;
use std::path::Path;

use calamine::{Data, Range, Reader, Xlsx};
use rust_xlsxwriter::Workbook;

/// The columns of an employee export, in order. The first row of every file.
pub const COLUMNS: [&str; 11] = [
    "employee_number",
    "full_name",
    "email",
    "phone",
    "birth_date",
    "gender",
    "department",
    "position",
    "hire_date",
    "status",
    "address",
];

/// What a spreadsheet takes as the start of a formula when a cell begins with it.
const FORMULA_STARTS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// The cell text, made safe to open in a spreadsheet: one that starts with a character a
/// spreadsheet reads as the start of a formula gets a leading `'`, which it then shows as text.
pub fn safe_cell(value: &str) -> String {
    if value.starts_with(FORMULA_STARTS) {
        format!("'{value}")
    } else {
        value.to_owned()
    }
}

/// The rows as UTF-8 CSV with a byte order mark, which Excel needs to read accented text.
pub fn csv_bytes(rows: &[Vec<String>]) -> laravel::Result<Vec<u8>> {
    let mut writer = csv::Writer::from_writer("\u{FEFF}".as_bytes().to_vec());
    for row in rows {
        writer.write_record(row).map_err(failed)?;
    }

    writer.into_inner().map_err(failed)
}

/// The rows as the only sheet of an xlsx workbook. Every cell is text, so nothing is ever a formula.
pub fn xlsx_bytes(rows: &[Vec<String>]) -> laravel::Result<Vec<u8>> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    for (row, cells) in rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            let (row, column) = (
                u32::try_from(row).map_err(failed)?,
                u16::try_from(column).map_err(failed)?,
            );
            sheet.write_string(row, column, cell).map_err(failed)?;
        }
    }

    workbook.save_to_buffer().map_err(failed)
}

fn failed(error: impl std::fmt::Display) -> laravel::Error {
    laravel::abort_with(500, format!("the spreadsheet could not be written: {error}"))
}

/// A row of an uploaded file. `number` is the row's number in the file, counted the way a
/// spreadsheet counts them, so the header is row 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetRow {
    pub number: usize,
    pub cells: Vec<String>,
}

/// Why an uploaded file could not be read, worded for the person who uploaded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetError(String);

impl fmt::Display for SheetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for SheetError {}

/// The rows of an uploaded xlsx workbook (its first sheet) or CSV file, told apart by the file's
/// extension. Every cell is trimmed the way a submitted form field is, and loses the `'` that
/// `safe_cell` puts in front of it, so an exported file reads back as it was. A date cell reads as
/// `YYYY-MM-DD` and a whole number without a fraction. Blank rows are left out, and the others keep
/// their numbers.
pub fn read_rows(bytes: &[u8], file_name: &str) -> Result<Vec<SheetRow>, SheetError> {
    let extension = Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    let rows = match extension.as_deref() {
        Some("xlsx") => workbook_rows(bytes)?,
        Some("csv") => csv_rows(bytes)?,
        _ => return Err(SheetError("File harus berformat .xlsx atau .csv.".to_owned())),
    };

    Ok(rows
        .into_iter()
        .filter(|row| row.cells.iter().any(|cell| !cell.is_empty()))
        .collect())
}

fn workbook_rows(bytes: &[u8]) -> Result<Vec<SheetRow>, SheetError> {
    // The file is whatever someone uploaded; a reader that trips over it must not take the request down...
    let sheet = std::panic::catch_unwind(|| first_sheet(bytes)).unwrap_or(None);
    let Some(sheet) = sheet else {
        return Err(SheetError(
            "File .xlsx tidak dapat dibaca. Simpan ulang sebagai buku kerja Excel (.xlsx) lalu coba lagi.".to_owned(),
        ));
    };
    let Some((top, left)) = sheet.start() else {
        return Ok(Vec::new());
    };

    // The sheet starts at its first used cell, so the rows and columns before it are added back.
    let (top, left) = (top as usize, left as usize);
    Ok(sheet
        .rows()
        .enumerate()
        .map(|(index, cells)| SheetRow {
            number: top + index + 1,
            cells: std::iter::repeat_n(String::new(), left)
                .chain(cells.iter().map(cell_text))
                .collect(),
        })
        .collect())
}

fn first_sheet(bytes: &[u8]) -> Option<Range<Data>> {
    let mut workbook = Xlsx::new(Cursor::new(bytes)).ok()?;

    workbook.worksheet_range_at(0)?.ok()
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::DateTime(moment) if moment.is_datetime() => {
            let (year, month, day, ..) = moment.to_ymd_hms_milli();
            format!("{year:04}-{month:02}-{day:02}")
        }
        Data::DateTimeIso(moment) => plain(moment.split('T').next().unwrap_or_default()),
        // A float shows without a fraction when it has none, so `1001.0` reads as `1001`.
        other => plain(&other.to_string()),
    }
}

fn csv_rows(bytes: &[u8]) -> Result<Vec<SheetRow>, SheetError> {
    let bytes = bytes.strip_prefix("\u{FEFF}".as_bytes()).unwrap_or(bytes);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter(bytes))
        .from_reader(bytes);

    let mut rows = Vec::new();
    // A line break inside a quoted cell starts a new line of the file but not a new row of the sheet.
    let mut breaks_in_cells = 0;
    for record in reader.records() {
        let record = record.map_err(|error| match error.kind() {
            csv::ErrorKind::Utf8 { .. } => SheetError("File .csv harus disimpan dengan enkode UTF-8.".to_owned()),
            _ => SheetError("File .csv tidak dapat dibaca.".to_owned()),
        })?;
        rows.push(SheetRow {
            number: first_line(bytes, record.position()).saturating_sub(breaks_in_cells),
            cells: record.iter().map(plain).collect(),
        });
        breaks_in_cells += record.iter().map(|cell| cell.matches('\n').count()).sum::<usize>();
    }

    Ok(rows)
}

/// The line a record starts on. The reader gives where it began to look for the record, which is
/// before the line breaks (and empty lines) it skipped to get there, so those are counted here.
fn first_line(bytes: &[u8], position: Option<&csv::Position>) -> usize {
    let Some(position) = position else {
        return 1;
    };
    let start = usize::try_from(position.byte()).unwrap_or(usize::MAX);
    let skipped = bytes
        .get(start..)
        .unwrap_or_default()
        .iter()
        .take_while(|byte| matches!(byte, b'\r' | b'\n'))
        .filter(|byte| **byte == b'\n')
        .count();

    usize::try_from(position.line())
        .unwrap_or(usize::MAX)
        .saturating_add(skipped)
}

/// Excel set to Indonesian writes CSV with `;` between cells, so the header line decides.
fn delimiter(bytes: &[u8]) -> u8 {
    let header = bytes
        .split(|byte| *byte == b'\n')
        .find(|line| !line.trim_ascii().is_empty())
        .unwrap_or_default();
    let count = |wanted: u8| header.iter().filter(|byte| **byte == wanted).count();

    if count(b';') > count(b',') { b';' } else { b',' }
}

/// The cell trimmed as the framework trims form input, without the `'` that `safe_cell` adds. Only
/// that `'` goes: one in front of anything else, such as `'abc`, was typed by someone and stays.
fn plain(cell: &str) -> String {
    let cell = trimmed(cell);
    match cell.strip_prefix('\'') {
        Some(rest) if rest.starts_with(FORMULA_STARTS) => trimmed(rest).to_owned(),
        _ => cell.to_owned(),
    }
}

fn trimmed(text: &str) -> &str {
    text.trim_matches(|character: char| character.is_whitespace() || character == '\0')
}
