//! The rates the application starts with, and where each comes from. A tenant loads them once, and
//! then adds rows of its own when a regulation changes; nothing here is read at calculation time.

use laravel::time::civil::{Date, date};

use super::rates::{Rate, RateKind};

const PP_58: &str = "PP 58 Tahun 2023 (LN 2023 No. 163), Lampiran";
const PMK_168: &str = "PMK 168 Tahun 2023";
const UU_PPH_21_5A: &str = "UU 7 Tahun 1983 s.t.d.t.d. UU 36 Tahun 2008 (LN 2008 No. 133) Pasal 21 ayat (5a)";
const PMK_101: &str = "PMK 101/PMK.010/2016 (BN 2016 No. 950) Pasal 1";
const UU_HPP: &str = "UU 7 Tahun 2021 (LN 2021 No. 246) Pasal 17 ayat (1) huruf a";
const PERPRES_64: &str = "Perpres 82 Tahun 2018 sebagaimana diubah Perpres 64 Tahun 2020, Pasal 30 dan 32 (peraturan.go.id/files/ps64-2020.pdf)";
const BPJS_TK: &str =
    "BPJS Ketenagakerjaan, artikel besaran iuran JHT, JKK, JKM, JP dan JKP, 17 Des 2025 (PP 44, 45, 46 Tahun 2015)";
const BPJS_TK_JP: &str =
    "Surat BPJS Ketenagakerjaan No. B/1226/022026 tanggal 25 Feb 2026 (PP 45 Tahun 2015 Pasal 29 ayat 3)";

const TER_A_UPPER: [i64; 43] = [
    5_400_000,
    5_650_000,
    5_950_000,
    6_300_000,
    6_750_000,
    7_500_000,
    8_550_000,
    9_650_000,
    10_050_000,
    10_350_000,
    10_700_000,
    11_050_000,
    11_600_000,
    12_500_000,
    13_750_000,
    15_100_000,
    16_950_000,
    19_750_000,
    24_150_000,
    26_450_000,
    28_000_000,
    30_050_000,
    32_400_000,
    35_400_000,
    39_100_000,
    43_850_000,
    47_800_000,
    51_400_000,
    56_300_000,
    62_200_000,
    68_600_000,
    77_500_000,
    89_000_000,
    103_000_000,
    125_000_000,
    157_000_000,
    206_000_000,
    337_000_000,
    454_000_000,
    550_000_000,
    695_000_000,
    910_000_000,
    1_400_000_000,
];
const TER_B_UPPER: [i64; 39] = [
    6_200_000,
    6_500_000,
    6_850_000,
    7_300_000,
    9_200_000,
    10_750_000,
    11_250_000,
    11_600_000,
    12_600_000,
    13_600_000,
    14_950_000,
    16_400_000,
    18_450_000,
    21_850_000,
    26_000_000,
    27_700_000,
    29_350_000,
    31_450_000,
    33_950_000,
    37_100_000,
    41_100_000,
    45_800_000,
    49_500_000,
    53_800_000,
    58_500_000,
    64_000_000,
    71_000_000,
    80_000_000,
    93_000_000,
    109_000_000,
    129_000_000,
    163_000_000,
    211_000_000,
    374_000_000,
    459_000_000,
    555_000_000,
    704_000_000,
    957_000_000,
    1_405_000_000,
];
const TER_C_UPPER: [i64; 40] = [
    6_600_000,
    6_950_000,
    7_350_000,
    7_800_000,
    8_850_000,
    9_800_000,
    10_950_000,
    11_200_000,
    12_050_000,
    12_950_000,
    14_150_000,
    15_550_000,
    17_050_000,
    19_500_000,
    22_700_000,
    26_600_000,
    28_100_000,
    30_100_000,
    32_600_000,
    35_400_000,
    38_900_000,
    43_000_000,
    47_400_000,
    51_200_000,
    55_800_000,
    60_400_000,
    66_700_000,
    74_500_000,
    83_200_000,
    95_600_000,
    110_000_000,
    134_000_000,
    169_000_000,
    221_000_000,
    390_000_000,
    463_000_000,
    561_000_000,
    709_000_000,
    965_000_000,
    1_419_000_000,
];

const TER_A_RATES: [i64; 16] = [
    0, 25, 50, 75, 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 500, 600,
];
const TER_B_RATES: [i64; 9] = [0, 25, 50, 75, 100, 150, 200, 250, 300];
const TER_C_RATES: [i64; 9] = [0, 25, 50, 75, 100, 125, 150, 175, 200];

fn day(year: i16, month: i8, day: i8) -> Date {
    date(year, month, day)
}

fn row(kind: RateKind, code: &str, from: Date, value: i64, source: &str, note: &str) -> Rate {
    Rate {
        id: 0,
        kind,
        code: code.to_owned(),
        effective_from: from,
        lower: 0,
        upper: None,
        value,
        source: source.to_owned(),
        verified: true,
        note: note.to_owned(),
    }
}

/// A table of effective rates: the rate of each row, then one more point for each step after.
fn ter(code: &str, uppers: &[i64], rates: &[i64]) -> Vec<Rate> {
    let from = day(2024, 1, 1);
    let source = format!("{PP_58} {code} (berlaku 1 Jan 2024; dilaksanakan PMK 168 Tahun 2023)");
    let note =
        "Disalin dari teks PDF resmi; tiap batas dicocokkan dengan terbilangnya, tarif dengan urutan dan contoh resmi";
    let mut rows = Vec::new();
    let mut lower = 0;
    for (index, upper) in uppers.iter().map(|upper| Some(*upper)).chain([None]).enumerate() {
        let bps = rates.get(index).copied().unwrap_or_else(|| {
            let last = rates.last().copied().unwrap_or(0);
            last + 100 * i64::try_from(index + 1 - rates.len()).unwrap_or(0)
        });
        rows.push(Rate {
            lower,
            upper,
            ..row(RateKind::Ter, code, from, bps, &source, note)
        });
        lower = upper.map_or(lower, |upper| upper + 1);
    }

    rows
}

/// Every rate the application knows, with where it comes from.
pub fn defaults() -> Vec<Rate> {
    let from_2024 = day(2024, 1, 1);
    let mut rows = Vec::new();
    rows.extend(ter("A", &TER_A_UPPER, &TER_A_RATES));
    rows.extend(ter("B", &TER_B_UPPER, &TER_B_RATES));
    rows.extend(ter("C", &TER_C_UPPER, &TER_C_RATES));

    let layers = [
        (0, Some(60_000_000), 500),
        (60_000_000, Some(250_000_000), 1_500),
        (250_000_000, Some(500_000_000), 2_500),
        (500_000_000, Some(5_000_000_000), 3_000),
        (5_000_000_000, None, 3_500),
    ];
    for (lower, upper, bps) in layers {
        rows.push(Rate {
            lower,
            upper,
            ..row(
                RateKind::TaxLayer,
                "-",
                day(2022, 1, 1),
                bps,
                UU_HPP,
                "Lapisan tarif tahunan; berlaku sejak tahun pajak 2022",
            )
        });
    }

    let single = [
        ("TK/0", 54_000_000),
        ("TK/1", 58_500_000),
        ("TK/2", 63_000_000),
        ("TK/3", 67_500_000),
    ];
    let married = [
        ("K/0", 58_500_000),
        ("K/1", 63_000_000),
        ("K/2", 67_500_000),
        ("K/3", 72_000_000),
    ];
    for (status, value) in single.into_iter().chain(married) {
        rows.push(row(
            RateKind::Ptkp,
            status,
            day(2016, 1, 1),
            value,
            PMK_101,
            "Rp54.000.000 untuk diri sendiri, ditambah Rp4.500.000 bila kawin dan Rp4.500.000 per tanggungan (paling banyak tiga). Tanpa tambahan istri berpenghasilan",
        ));
    }
    rows.push(row(
        RateKind::PositionCost,
        "-",
        from_2024,
        500,
        &format!("{PMK_168} Pasal 10 ayat (2)"),
        "5% dari penghasilan bruto",
    ));
    rows.push(row(
        RateKind::PositionCostCap,
        "-",
        from_2024,
        500_000,
        &format!("{PMK_168} Pasal 10 ayat (2)"),
        "Paling banyak Rp500.000 sebulan (Rp6.000.000 setahun)",
    ));

    let kes = "Iuran 5% upah: 4% pemberi kerja dan 1% pekerja; batas upah Rp12.000.000 sebulan. Tanggal berlaku asli lebih awal; dipakai sejak 2024 karena tarif sebelumnya tidak dimuat";
    rows.push(row(RateKind::HealthEmployer, "-", from_2024, 400, PERPRES_64, kes));
    rows.push(row(RateKind::HealthEmployee, "-", from_2024, 100, PERPRES_64, kes));
    rows.push(row(RateKind::HealthCap, "-", from_2024, 12_000_000, PERPRES_64, kes));

    let tk = "Tarif tidak berubah sejak PP 44, 45, 46 Tahun 2015; dipakai sejak 2024";
    rows.push(row(RateKind::JhtEmployer, "-", from_2024, 370, BPJS_TK, tk));
    rows.push(row(RateKind::JhtEmployee, "-", from_2024, 200, BPJS_TK, tk));
    rows.push(row(RateKind::JpEmployer, "-", from_2024, 200, BPJS_TK, tk));
    rows.push(row(RateKind::JpEmployee, "-", from_2024, 100, BPJS_TK, tk));
    rows.push(row(RateKind::Jkm, "-", from_2024, 30, BPJS_TK, tk));
    for (class, bps) in [("1", 24), ("2", 54), ("3", 89), ("4", 127), ("5", 174)] {
        rows.push(row(
            RateKind::Jkk,
            class,
            from_2024,
            bps,
            BPJS_TK,
            "Ditanggung pemberi kerja menurut kelas risiko tempat kerja",
        ));
    }
    let jp = "Batas upah Jaminan Pensiun naik tiap 1 Maret. Tahun sebelum Maret 2025 tidak dimuat karena angkanya belum diperiksa";
    rows.push(row(RateKind::JpCap, "-", day(2025, 3, 1), 10_547_400, BPJS_TK_JP, jp));
    rows.push(row(RateKind::JpCap, "-", day(2026, 3, 1), 11_086_300, BPJS_TK_JP, jp));

    rows.push(Rate {
        // Not checked: the law says the rate is 20% higher, but how that meets the monthly table is
        // not regulated, and whether a NIK counts as an NPWP is for the tax office's system to say.
        verified: false,
        ..row(
            RateKind::NoTaxIdSurcharge,
            "-",
            from_2024,
            2_000,
            UU_PPH_21_5A,
            "Pajak menjadi 120% bagi yang tanpa NPWP. Tidak berlaku bila NIK valid dan terintegrasi dengan DJP (PENG-6/PJ.09/2024, dibaca 16 Des 2026). Penerapan pada tarif efektif bulanan belum diatur rinci. Periksa ke konsultan pajak. Nilai 0 dengan tanggal baru mematikannya",
        )
    });
    rows.push(row(
        RateKind::Art26,
        "-",
        from_2024,
        2_000,
        &format!("{PMK_168} Pasal 14 ayat (1)"),
        "PPh Pasal 26 final 20% dari jumlah bruto penghasilan pegawai luar negeri tanpa perjanjian penghindaran pajak berganda. Tarif P3B tidak dihitung",
    ));

    rows
}
