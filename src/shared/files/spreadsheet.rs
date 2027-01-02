use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Cursor, Read};
use std::path::Path;

use calamine::{Data, Reader, Xls, Xlsx};
use laravel::time::ToSpan;
use laravel::time::civil::DateTime;
use rust_xlsxwriter::Workbook;
use zip::ZipArchive;

/// The most data rows one file may hold.
pub const MAX_ROWS: usize = 5_000;

/// What a spreadsheet takes as the start of a formula when a cell begins with it.
const FORMULA_STARTS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// What starts another cell, or line, in a spreadsheet that splits a CSV at something else than
/// the comma it was written with.
const CELL_BREAKS: [char; 4] = [';', '\t', '\n', '\r'];

/// The cell text, made safe to open in a spreadsheet: wherever it would start a cell with a
/// character a spreadsheet reads as the start of a formula, at its own start or after a separator
/// inside it, a `'` is put there, which the spreadsheet then shows as text.
pub fn safe_cell(value: &str) -> String {
    value
        .split_inclusive(CELL_BREAKS)
        .enumerate()
        .map(|(place, piece)| {
            if needs_guard(place, piece) {
                format!("'{piece}")
            } else {
                piece.to_owned()
            }
        })
        .collect()
}

/// Whether the `place`th piece of a cell, split after each break, would be run as a formula.
fn needs_guard(place: usize, piece: &str) -> bool {
    match place {
        0 => piece.starts_with(FORMULA_STARTS),
        // Spaces and a quote can stand before the sign in a cell that splitting made.
        _ => piece.trim_start_matches([' ', '"']).starts_with(['=', '+', '-', '@']),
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

/// The most rows `read_rows` gives back: the header and one row more than an import takes, which is
/// enough to tell that a file is too long without reading all of it.
const MAX_READ_ROWS: usize = MAX_ROWS + 2;
/// The workbook columns that are read. An employee has 11; a cell far to the right is ignored.
const MAX_COLUMNS: usize = 64;
/// How large a workbook (a zip file) may be once unpacked.
const MAX_UNPACKED_BYTES: u64 = 50 * 1024 * 1024;

/// The rows of an uploaded xlsx workbook (its first sheet) or CSV file, told apart by the file's
/// extension. Every cell is trimmed the way a submitted form field is, and loses the `'` that
/// `safe_cell` puts in front of it, so an exported file reads back as it was. A date cell reads as
/// `YYYY-MM-DD` and a whole number without a fraction. Blank rows are left out, and the others keep
/// their numbers. Reading stops after `MAX_ROWS + 2` rows that are not blank.
pub fn read_rows(bytes: &[u8], file_name: &str) -> Result<Vec<SheetRow>, SheetError> {
    let extension = Path::new(file_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);

    match extension.as_deref() {
        Some("xlsx") => workbook_rows(bytes),
        Some("csv") => csv_rows(bytes),
        _ => Err(SheetError("Berkas harus berformat .xlsx atau .csv.".to_owned())),
    }
}

fn workbook_rows(bytes: &[u8]) -> Result<Vec<SheetRow>, SheetError> {
    // The file is whatever someone uploaded; a reader that trips over it must not take the request down...
    std::panic::catch_unwind(|| {
        check_unpacked_size(bytes)?;
        first_sheet_rows(bytes).ok_or_else(unreadable_workbook)
    })
    .unwrap_or_else(|_| Err(unreadable_workbook()))
}

/// Refuses a workbook that unpacks to more than `MAX_UNPACKED_BYTES`. Each part is unpacked into
/// nothing to find out, because the sizes a zip file states about itself can be made up.
fn check_unpacked_size(bytes: &[u8]) -> Result<(), SheetError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| unreadable_workbook())?;
    let mut left = MAX_UNPACKED_BYTES;
    for index in 0..archive.len() {
        let part = archive.by_index(index).map_err(|_| unreadable_workbook())?;
        let unpacked = io::copy(&mut part.take(left + 1), &mut io::sink()).map_err(|_| unreadable_workbook())?;
        if unpacked > left {
            return Err(SheetError("Isi file .xlsx terlalu besar untuk diimpor.".to_owned()));
        }
        left -= unpacked;
    }

    Ok(())
}

/// The rows of the first sheet, read cell by cell: only cells that hold something take memory,
/// never the grid between them, however far apart they are.
fn first_sheet_rows(bytes: &[u8]) -> Option<Vec<SheetRow>> {
    let mut workbook = Xlsx::new(Cursor::new(bytes)).ok()?;
    let name = workbook.sheet_names().into_iter().next()?;
    let mut cells = workbook.worksheet_cells_reader(&name).ok()?;

    let mut rows: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    while let Some(cell) = cells.next_cell().ok()? {
        let (row, column) = cell.get_position();
        let column = column as usize;
        let text = cell_text(&Data::from(cell.get_value().clone()));
        if column >= MAX_COLUMNS || text.is_empty() {
            continue;
        }
        if !rows.contains_key(&row) && rows.len() == MAX_READ_ROWS {
            break;
        }

        let values = rows.entry(row).or_default();
        if values.len() <= column {
            values.resize(column + 1, String::new());
        }
        values[column] = text;
    }

    let width = rows.values().map(Vec::len).max().unwrap_or_default();
    Some(
        rows.into_iter()
            .map(|(row, mut cells)| {
                cells.resize(width, String::new());
                SheetRow {
                    number: row as usize + 1,
                    cells,
                }
            })
            .collect(),
    )
}

/// A cell of a table whose dates keep their time of day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableCell {
    Text(String),
    Moment(DateTime),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRow {
    /// As a spreadsheet counts them, from 1.
    pub number: usize,
    pub cells: Vec<TableCell>,
}

/// What a file is, by how it begins: machines often name their text exports `.xls`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Xlsx,
    Xls,
    Text,
}

pub fn file_kind(bytes: &[u8]) -> FileKind {
    if bytes.starts_with(b"PK\x03\x04") {
        FileKind::Xlsx
    } else if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        FileKind::Xls
    } else {
        FileKind::Text
    }
}

/// The first `limit` rows that are not blank, of the first sheet of an xlsx or xls workbook, or of
/// a text file parted by `,`, `;` or tabs. An xlsx is read cell by cell; an xls has to be held
/// whole, so its size is the caller's to bound.
pub fn read_table(bytes: &[u8], limit: usize) -> Result<Vec<TableRow>, SheetError> {
    match file_kind(bytes) {
        FileKind::Text => text_table(bytes, limit),
        // As above: a reader that trips over an upload must not take the request down.
        FileKind::Xlsx => std::panic::catch_unwind(|| {
            check_unpacked_size(bytes)?;
            xlsx_table(bytes, limit).ok_or_else(unreadable_workbook)
        })
        .unwrap_or_else(|_| Err(unreadable_workbook())),
        FileKind::Xls => std::panic::catch_unwind(|| xls_table(bytes, limit).ok_or_else(unreadable_workbook))
            .unwrap_or_else(|_| Err(unreadable_workbook())),
    }
}

fn xlsx_table(bytes: &[u8], limit: usize) -> Option<Vec<TableRow>> {
    let mut workbook = Xlsx::new(Cursor::new(bytes)).ok()?;
    let name = workbook.sheet_names().into_iter().next()?;
    let mut cells = workbook.worksheet_cells_reader(&name).ok()?;

    let mut rows: BTreeMap<u32, Vec<TableCell>> = BTreeMap::new();
    while let Some(cell) = cells.next_cell().ok()? {
        let (row, column) = cell.get_position();
        let column = column as usize;
        let value = table_cell(&Data::from(cell.get_value().clone()));
        if column >= MAX_COLUMNS || value == TableCell::Text(String::new()) {
            continue;
        }
        if !rows.contains_key(&row) && rows.len() == limit {
            break;
        }
        let values = rows.entry(row).or_default();
        if values.len() <= column {
            values.resize(column + 1, TableCell::Text(String::new()));
        }
        values[column] = value;
    }

    Some(
        rows.into_iter()
            .map(|(row, cells)| TableRow {
                number: row as usize + 1,
                cells,
            })
            .collect(),
    )
}

fn xls_table(bytes: &[u8], limit: usize) -> Option<Vec<TableRow>> {
    let mut workbook = Xls::new(Cursor::new(bytes)).ok()?;
    let name = workbook.sheet_names().into_iter().next()?;
    let range = workbook.worksheet_range(&name).ok()?;
    let first = range.start().map_or(0, |(row, _)| row as usize);
    let left = range.start().map_or(0, |(_, column)| column as usize);

    Some(
        range
            .rows()
            .enumerate()
            .map(|(at, row)| {
                let mut cells = vec![TableCell::Text(String::new()); left.min(MAX_COLUMNS)];
                cells.extend(row.iter().take(MAX_COLUMNS.saturating_sub(left)).map(table_cell));

                TableRow {
                    number: first + at + 1,
                    cells,
                }
            })
            .filter(|row| row.cells.iter().any(|cell| *cell != TableCell::Text(String::new())))
            .take(limit)
            .collect(),
    )
}

fn text_table(bytes: &[u8], limit: usize) -> Result<Vec<TableRow>, SheetError> {
    let unreadable = || SheetError("Berkas teks tidak dapat dibaca. Simpan dengan enkode UTF-8.".to_owned());
    let bytes = bytes.strip_prefix("\u{FEFF}".as_bytes()).unwrap_or(bytes);
    let header = bytes
        .split(|byte| *byte == b'\n')
        .find(|line| !line.trim_ascii().is_empty());
    let parted_by_tabs = header.is_some_and(|line| line.contains(&b'\t'));
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(if parted_by_tabs { b'\t' } else { delimiter(bytes) })
        .from_reader(bytes);

    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| unreadable())?;
        let number = first_line(bytes, record.position());
        let cells: Vec<String> = record.iter().map(plain).collect();
        if cells.iter().all(String::is_empty) {
            continue;
        }
        rows.push(TableRow {
            number,
            cells: cells.into_iter().take(MAX_COLUMNS).map(TableCell::Text).collect(),
        });
        if rows.len() == limit {
            break;
        }
    }

    Ok(rows)
}

fn table_cell(cell: &Data) -> TableCell {
    let moment = match cell {
        Data::DateTime(value) if value.is_datetime() => {
            let (year, month, day, hour, minute, second, milli) = value.to_ymd_hms_milli();
            let whole = DateTime::new(
                i16::try_from(year).unwrap_or_default(),
                i8::try_from(month).unwrap_or_default(),
                i8::try_from(day).unwrap_or_default(),
                i8::try_from(hour).unwrap_or_default(),
                i8::try_from(minute).unwrap_or_default(),
                i8::try_from(second).unwrap_or_default(),
                0,
            );
            // Excel keeps a time as a fraction of a day, which can fall a hair short of the second.
            whole
                .and_then(|at| at.checked_add(i64::from(milli >= 500).seconds()))
                .ok()
        }
        Data::DateTimeIso(text) => text.parse::<DateTime>().ok(),
        _ => None,
    };

    moment.map_or_else(|| TableCell::Text(cell_text(cell)), TableCell::Moment)
}

fn unreadable_workbook() -> SheetError {
    SheetError(
        "Berkas .xlsx tidak dapat dibaca. Simpan ulang sebagai buku kerja Excel (.xlsx) lalu coba lagi.".to_owned(),
    )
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
            csv::ErrorKind::Utf8 { .. } => SheetError("Berkas .csv harus disimpan dengan enkode UTF-8.".to_owned()),
            _ => SheetError("Berkas .csv tidak dapat dibaca.".to_owned()),
        })?;
        let number = first_line(bytes, record.position()).saturating_sub(breaks_in_cells);
        breaks_in_cells += record.iter().map(|cell| cell.matches('\n').count()).sum::<usize>();

        let cells: Vec<String> = record.iter().map(plain).collect();
        if cells.iter().all(String::is_empty) {
            continue;
        }
        rows.push(SheetRow { number, cells });
        if rows.len() == MAX_READ_ROWS {
            break;
        }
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

/// The cell trimmed as the framework trims form input, without the `'`s that `safe_cell` adds. Only
/// those go: one in front of anything else, such as `'abc`, was typed by someone and stays.
/// A NUL character is dropped wherever it is: nobody typed it, and PostgreSQL cannot store it.
fn plain(cell: &str) -> String {
    let cell = cell.replace('\0', "");
    let read: String = cell
        .trim()
        .split_inclusive(CELL_BREAKS)
        .enumerate()
        .map(|(place, piece)| match piece.strip_prefix('\'') {
            Some(rest) if needs_guard(place, rest) => rest,
            _ => piece,
        })
        .collect();

    read.trim().to_owned()
}
