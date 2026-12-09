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

/// The cell text, made safe to open in a spreadsheet: one that starts with a character a
/// spreadsheet reads as the start of a formula gets a leading `'`, which it then shows as text.
pub fn safe_cell(value: &str) -> String {
    if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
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
