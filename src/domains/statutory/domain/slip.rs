//! The yearly figures of a person's PPh 21, in the order of the columns of the withholding slip
//! (Form 1721-A1). It is data for whoever files the slip, not the slip.

use serde_json::Value;

/// The columns of the yearly file.
pub const SLIP_COLUMNS: [&str; 15] = [
    "Tahun pajak",
    "Nomor karyawan",
    "Nama",
    "NPWP",
    "NIK",
    "Status PTKP",
    "Penghasilan bruto setahun",
    "Biaya jabatan",
    "Iuran pensiun dan hari tua",
    "Penghasilan neto",
    "PTKP",
    "Penghasilan kena pajak",
    "PPh 21 terutang setahun",
    "PPh 21 dipotong setahun",
    "Catatan",
];

/// Said in every row of the file, so that it cannot be taken for what it is not. `app` is the
/// application's name.
pub fn slip_note(app: &str) -> String {
    format!("Data bantu dari {app}. Bukan bukti potong dan bukan dokumen DJP.")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slip {
    pub status: String,
    pub gross: i64,
    pub position_cost: i64,
    pub pension: i64,
    pub net: i64,
    pub ptkp: i64,
    pub taxable: i64,
    pub owed: i64,
    pub withheld: i64,
}

impl Slip {
    /// What the last period of a year says, with the tax it took then. `None` for a month figured
    /// by the monthly table: only the last period has the year's figures.
    pub fn of_last_period(working: &Value, taken: i64) -> Option<Self> {
        if working["method"] != "annual" {
            return None;
        }
        let number = |name: &str| working[name].as_i64();

        Some(Self {
            status: working["status"].as_str()?.to_owned(),
            gross: number("year_gross")?,
            position_cost: number("position_cost")?,
            pension: number("year_pension")?,
            net: number("net")?,
            ptkp: number("ptkp")?,
            taxable: number("taxable")?,
            owed: number("annual_tax")?,
            withheld: number("withheld_before")? + taken,
        })
    }

    /// The figures, in the order of the columns from the seventh on.
    pub fn figures(&self) -> [i64; 8] {
        [
            self.gross,
            self.position_cost,
            self.pension,
            self.net,
            self.ptkp,
            self.taxable,
            self.owed,
            self.withheld,
        ]
    }
}
