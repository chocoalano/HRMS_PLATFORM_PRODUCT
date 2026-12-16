//! What attendance's forms send.

use std::net::IpAddr;

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;

use crate::domains::attendance::{
    AccessPoint, ClockCommand, Connection, CorrectionCommand, Direction, Evidence, FacePolicy, FillRoster, Hours,
    Identifier, NetworkRule, Point, Reading, ReadingFault, ShiftDetails, SiteDetails, SiteNetwork, Source, Zone,
    direction_of, minute_of,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

#[laravel::input]
pub struct SiteForm {
    #[validate(
        required.message("Isi nama lokasi."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama lokasi"
    )]
    pub name: String,
    pub branch_id: Option<u64>,
    #[validate(
        required.message("Isi garis lintang."),
        min_value(-90).message("Garis lintang antara -90 dan 90."),
        max_value(90).message("Garis lintang antara -90 dan 90."),
        invalid = "Garis lintang harus angka.",
        label = "Garis lintang"
    )]
    pub latitude: f64,
    #[validate(
        required.message("Isi garis bujur."),
        min_value(-180).message("Garis bujur antara -180 dan 180."),
        max_value(180).message("Garis bujur antara -180 dan 180."),
        invalid = "Garis bujur harus angka.",
        label = "Garis bujur"
    )]
    pub longitude: f64,
    #[validate(
        required.message("Isi radius."),
        min_value(10).message("Radius paling kecil 10 meter."),
        max_value(5000).message("Radius paling besar 5000 meter."),
        invalid = "Radius harus angka bulat.",
        label = "Radius"
    )]
    pub radius_m: i64,
    #[validate(
        required.message("Pilih zona waktu."),
        one_of("wib", "wita", "wit").message("Zona waktu tidak valid.")
    )]
    pub zone: String,
    #[validate(max_length(2000).message("Daftar IP terlalu panjang."), label = "Daftar IP")]
    pub allowed_networks: Option<String>,
    #[validate(max_items(20).message("Paling banyak :max Wi-Fi."), label = "Wi-Fi")]
    pub wifi: Option<Vec<WifiForm>>,
    #[validate(one_of("review", "block").message("Pilihan tidak valid."))]
    pub network_rule: Option<String>,
}

/// One Wi-Fi of a site.
#[laravel::input]
pub struct WifiForm {
    #[validate(max_length(32).message("Nama Wi-Fi paling banyak :max karakter."), label = "Nama Wi-Fi")]
    pub ssid: Option<String>,
    #[validate(max_length(17).message("BSSID berbentuk aa:bb:cc:dd:ee:ff."), label = "BSSID")]
    pub bssid: Option<String>,
}

impl SiteForm {
    pub fn details(self) -> SiteDetails {
        SiteDetails {
            name: self.name,
            branch_id: self.branch_id,
            point: Point {
                latitude: self.latitude,
                longitude: self.longitude,
            },
            radius_m: u32::try_from(self.radius_m).expect("validated"),
            zone: Zone::parse(&self.zone).expect("validated"),
            network: SiteNetwork {
                addresses: self.allowed_networks.unwrap_or_default(),
                wifi: self
                    .wifi
                    .unwrap_or_default()
                    .into_iter()
                    .map(|one| AccessPoint {
                        ssid: one.ssid,
                        bssid: one.bssid,
                    })
                    .collect(),
                rule: match self.network_rule.as_deref() {
                    Some("block") => NetworkRule::Block,
                    _ => NetworkRule::Review,
                },
            },
        }
    }
}

impl ValidatesRequest for SiteForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// A kiosk to register: where it stands, and whether it compares faces.
#[laravel::input]
pub struct KioskForm {
    #[validate(
        required.message("Isi nama kiosk."),
        max_length(100).message("Nama paling banyak :max karakter."),
        label = "Nama kiosk"
    )]
    pub name: String,
    #[validate(required.message("Pilih lokasinya."), invalid = "Lokasi tidak valid.", label = "Lokasi")]
    pub site_id: u64,
    #[validate(one_of("photo", "verify").message("Pilihan tidak valid."))]
    pub face_policy: Option<String>,
}

impl KioskForm {
    pub fn policy(&self) -> FacePolicy {
        match self.face_policy.as_deref() {
            Some("verify") => FacePolicy::Verify,
            _ => FacePolicy::Photo,
        }
    }
}

impl ValidatesRequest for KioskForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// What may change of a kiosk. Where it stands does not: register another there.
#[laravel::input]
pub struct KioskChangeForm {
    #[validate(
        required.message("Isi nama kiosk."),
        max_length(100).message("Nama paling banyak :max karakter."),
        label = "Nama kiosk"
    )]
    pub name: String,
    #[validate(one_of("photo", "verify").message("Pilihan tidak valid."))]
    pub face_policy: Option<String>,
}

impl KioskChangeForm {
    pub fn policy(&self) -> FacePolicy {
        match self.face_policy.as_deref() {
            Some("verify") => FacePolicy::Verify,
            _ => FacePolicy::Photo,
        }
    }
}

impl ValidatesRequest for KioskChangeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// A face to keep for someone, with the photo it is made from. The photo is not kept.
#[laravel::input]
pub struct FaceForm {
    #[validate(required.message("Pilih karyawan."), invalid = "Karyawan tidak valid.", label = "Karyawan")]
    pub employee_id: u64,
    #[validate(
        required.message("Pilih foto wajah."),
        mimes("jpg", "png").message("Foto harus JPG atau PNG."),
        max_kilobytes(3072).message("Ukuran foto paling besar 3 MB."),
        invalid = "Pilih foto wajah.",
        label = "Foto"
    )]
    pub photo: UploadedFile,
    /// That the person said yes to having their face kept.
    pub consent: Option<bool>,
}

impl ValidatesRequest for FaceForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// A tap at a kiosk. The kiosk has no account: its token was checked before this was read.
#[laravel::input]
pub struct KioskTapForm {
    #[validate(max_length(32).message("PIN terlalu panjang."), label = "PIN")]
    pub pin: Option<String>,
    #[validate(max_length(400).message("Kode terlalu panjang."), label = "Kode")]
    pub code: Option<String>,
    #[validate(one_of("in", "out").message("Arah harus `in` atau `out`."))]
    pub direction: Option<String>,
    #[validate(
        required.message("Kirim foto wajah di field `photo`."),
        mimes("jpg", "png").message("Foto harus JPG atau PNG."),
        max_kilobytes(3072).message("Ukuran foto paling besar 3 MB."),
        invalid = "Kirim foto wajah di field `photo`.",
        label = "Foto"
    )]
    pub photo: UploadedFile,
}

impl KioskTapForm {
    /// What says who it is: the PIN, or the code. One of them, and not both.
    pub fn who(&self) -> Option<Identifier<'_>> {
        match (self.pin.as_deref(), self.code.as_deref()) {
            (Some(pin), None) if !pin.trim().is_empty() => Some(Identifier::Pin(pin.trim())),
            (None, Some(code)) if !code.trim().is_empty() => Some(Identifier::Code(code.trim())),
            _ => None,
        }
    }

    pub fn direction(&self) -> Option<Direction> {
        match self.direction.as_deref() {
            Some("in") => Some(Direction::In),
            Some("out") => Some(Direction::Out),
            _ => None,
        }
    }
}

impl ValidatesRequest for KioskTapForm {
    // Whoever calls was admitted by the kiosk's token before the body was read.
    async fn authorize(_: &Request) -> laravel::Result<bool> {
        Ok(true)
    }
}

/// The addresses and ranges every site accepts besides its own.
#[laravel::input]
pub struct CompanyNetworksForm {
    #[validate(max_length(2000).message("Daftar IP terlalu panjang."), label = "Daftar IP")]
    pub allowed_networks: Option<String>,
}

impl ValidatesRequest for CompanyNetworksForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

#[laravel::input]
pub struct AssignmentForm {
    #[validate(required.message("Pilih karyawan."), label = "Karyawan")]
    pub employee_ids: Vec<u64>,
    #[validate(required.message("Pilih lokasi."), label = "Lokasi")]
    pub site_id: u64,
    pub flexible: Option<bool>,
    #[validate(required.message("Isi tanggal mulai."), invalid = "Tanggal tidak valid.", label = "Mulai")]
    pub starts_on: Date,
}

impl ValidatesRequest for AssignmentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// Refuses outright, so ask first whether the person decides by permission or by their own reports.
async fn keeper_or_reviewer(request: &Request) -> laravel::Result<bool> {
    let workspace = request.extension::<Workspace>().or_abort(500)?;
    let needed = if workspace.can(permission::ATTENDANCE_APPROVE).await? {
        permission::ATTENDANCE_APPROVE
    } else {
        permission::SELF_VIEW
    };

    Workspace::allows(request, needed).await
}

/// Refuses outright, so ask first which of the two the person would come in by: whoever keeps
/// attendance, or a manager arranging their own reports.
async fn keeper_or_manager(request: &Request) -> laravel::Result<bool> {
    let workspace = request.extension::<Workspace>().or_abort(500)?;
    let needed = if workspace.can(permission::ATTENDANCE_MANAGE).await? {
        permission::ATTENDANCE_MANAGE
    } else {
        permission::SELF_VIEW
    };

    Workspace::allows(request, needed).await
}

#[laravel::input]
pub struct ShiftForm {
    #[validate(
        required.message("Isi kode shift."),
        max_length(20).message(":Attribute paling banyak :max karakter."),
        label = "Kode"
    )]
    pub code: String,
    #[validate(
        required.message("Isi nama shift."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama shift"
    )]
    pub name: String,
    #[validate(required.message("Isi jam mulai."))]
    pub starts: String,
    #[validate(required.message("Isi jam selesai."))]
    pub ends: String,
    #[validate(
        required.message("Isi lama istirahat."),
        min_value(0).message("Istirahat tidak boleh kurang dari 0."),
        max_value(600).message("Istirahat paling lama 600 menit."),
        invalid = "Istirahat harus angka bulat.",
        label = "Istirahat"
    )]
    pub break_minutes: i64,
    #[validate(
        required.message("Isi toleransi terlambat."),
        min_value(0).message("Toleransi tidak boleh kurang dari 0."),
        max_value(240).message("Toleransi paling lama 240 menit."),
        invalid = "Toleransi harus angka bulat.",
        label = "Toleransi"
    )]
    pub tolerance_minutes: i64,
}

impl ShiftForm {
    /// `None` when a clock time is not one.
    pub fn details(self) -> Option<ShiftDetails> {
        Some(ShiftDetails {
            hours: Hours {
                start_minute: minute_of(&self.starts)?,
                end_minute: minute_of(&self.ends)?,
                break_minutes: u16::try_from(self.break_minutes).ok()?,
                tolerance_minutes: u16::try_from(self.tolerance_minutes).ok()?,
            },
            code: self.code,
            name: self.name,
        })
    }
}

impl ValidatesRequest for ShiftForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

#[laravel::input]
pub struct RosterForm {
    #[validate(required.message("Pilih karyawan."), label = "Karyawan")]
    pub employee_ids: Vec<u64>,
    #[validate(required.message("Isi tanggal mulai."), invalid = "Tanggal tidak valid.", label = "Dari")]
    pub from: Date,
    #[validate(required.message("Isi tanggal selesai."), invalid = "Tanggal tidak valid.", label = "Sampai")]
    pub to: Date,
    #[validate(required.message("Pilih hari dalam minggu."), label = "Hari")]
    pub weekdays: Vec<u8>,
    /// A shift's id, or `off` for a day off.
    #[validate(required.message("Pilih shift atau libur."), label = "Shift")]
    pub shift: String,
    /// Add as another shift of the day instead of taking the place of what is there.
    pub split: Option<bool>,
}

impl RosterForm {
    /// `None` when the shift named is neither a day off nor a number.
    pub fn asked(self) -> Option<FillRoster> {
        let shift_id = match self.shift.as_str() {
            "off" => None,
            id => Some(id.parse().ok()?),
        };

        Some(FillRoster {
            employee_ids: self.employee_ids,
            from: self.from,
            to: self.to,
            weekdays: self.weekdays,
            shift_id,
            split: self.split.unwrap_or_default(),
        })
    }
}

impl ValidatesRequest for RosterForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        keeper_or_manager(request).await
    }
}

#[laravel::input]
pub struct RosterCopyForm {
    #[validate(required.message("Pilih minggu."), invalid = "Tanggal tidak valid.", label = "Minggu")]
    pub week: Date,
    #[validate(required.message("Pilih karyawan."), label = "Karyawan")]
    pub employee_ids: Vec<u64>,
}

impl ValidatesRequest for RosterCopyForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        keeper_or_manager(request).await
    }
}

/// A removal, with nothing to fill in but the tenant of the page.
#[laravel::input]
pub struct RosterRemoval {
    pub tenant: Option<String>,
}

impl ValidatesRequest for RosterRemoval {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        keeper_or_manager(request).await
    }
}

/// Which week a page shows.
#[laravel::query]
pub struct WeekQuery {
    pub week: Option<String>,
}

/// A clock-in or clock-out from the browser, with the picture just taken. The time is the
/// server's; what the device says is kept beside it.
#[laravel::input]
pub struct PunchForm {
    #[validate(
        required.message("Posisi belum terbaca. Izinkan lokasi di browser lalu coba lagi."),
        min_value(-90).message("Posisi tidak valid."),
        max_value(90).message("Posisi tidak valid."),
        invalid = "Posisi tidak valid.",
        label = "Posisi"
    )]
    pub latitude: f64,
    #[validate(
        required.message("Posisi belum terbaca. Izinkan lokasi di browser lalu coba lagi."),
        min_value(-180).message("Posisi tidak valid."),
        max_value(180).message("Posisi tidak valid."),
        invalid = "Posisi tidak valid.",
        label = "Posisi"
    )]
    pub longitude: f64,
    pub accuracy: Option<f64>,
    #[validate(
        required.message("Ambil foto selfie lebih dulu."),
        mimes("jpg", "png").message("Foto harus JPG atau PNG."),
        max_kilobytes(3072).message("Ukuran foto paling besar 3 MB."),
        invalid = "Ambil foto selfie lebih dulu.",
        label = "Selfie"
    )]
    pub selfie: UploadedFile,
    #[validate(max_length(300).message("Alasan paling banyak :max karakter."), label = "Alasan")]
    pub reason: Option<String>,
    #[validate(
        required.message("Muat ulang halaman lalu coba lagi."),
        max_length(64).message("Muat ulang halaman lalu coba lagi.")
    )]
    pub client_key: String,
    pub device_at: Option<String>,
    /// Kept in the browser while there was no connection.
    pub offline: Option<bool>,
}

impl PunchForm {
    pub async fn command(self, direction: Direction, ip: IpAddr) -> laravel::Result<ClockCommand> {
        Ok(ClockCommand {
            direction,
            source: if self.offline.unwrap_or_default() {
                Source::Offline
            } else {
                Source::Web
            },
            point: Point {
                latitude: self.latitude,
                longitude: self.longitude,
            },
            accuracy_m: self.accuracy,
            mocked: false,
            connection: Connection::new(ip, None, None),
            kiosk: None,
            reason: self.reason,
            device_at: self.device_at.and_then(|at| at.parse::<Timestamp>().ok()),
            client_key: self.client_key,
            selfie: self.selfie.bytes().await?.to_vec(),
        })
    }
}

impl ValidatesRequest for PunchForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// What someone says a day's times were. Clock times are `HH:MM` as the clocks at their site show.
#[laravel::input]
pub struct CorrectionForm {
    #[validate(required.message("Isi tanggalnya."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub work_date: Date,
    pub entry_id: Option<u64>,
    pub clock_in: Option<String>,
    pub clock_out: Option<String>,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
    #[validate(
        mimes("pdf", "jpg", "png").message("Bukti harus PDF, JPG, atau PNG."),
        max_kilobytes(5120).message("Ukuran bukti paling besar 5 MB."),
        invalid = "Bukti tidak bisa dibaca.",
        label = "Bukti"
    )]
    pub evidence: Option<UploadedFile>,
}

impl CorrectionForm {
    /// The clock time that is not one, by the field it was typed in.
    pub async fn command(self) -> laravel::Result<Result<CorrectionCommand, &'static str>> {
        let minute = |typed: &Option<String>| match typed.as_deref().map(str::trim) {
            None | Some("") => Ok(None),
            Some(clock) => minute_of(clock).map(Some).ok_or(()),
        };
        let Ok(clock_in) = minute(&self.clock_in) else {
            return Ok(Err("clock_in"));
        };
        let Ok(clock_out) = minute(&self.clock_out) else {
            return Ok(Err("clock_out"));
        };
        let evidence = match self.evidence {
            Some(file) => Some(Evidence {
                name: file.client_name().to_owned(),
                contents: file.bytes().await?.to_vec(),
            }),
            None => None,
        };

        Ok(Ok(CorrectionCommand {
            work_date: self.work_date,
            entry_id: self.entry_id,
            clock_in,
            clock_out,
            reason: self.reason,
            evidence,
        }))
    }
}

impl ValidatesRequest for CorrectionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// Approved or not, and why. Whether it is theirs to decide is the use case's to say.
#[laravel::input]
pub struct DecisionForm {
    #[validate(required.message("Pilih setujui atau tolak."))]
    pub approved: bool,
    #[validate(max_length(300).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
}

impl ValidatesRequest for DecisionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        keeper_or_reviewer(request).await
    }
}

/// A shift of one's own for one of a colleague's. Whether the two can change hands is the use
/// case's to say.
#[laravel::input]
pub struct SwapForm {
    #[validate(required.message("Pilih shift Anda."), invalid = "Shift tidak valid.", label = "Shift Anda")]
    pub entry_id: u64,
    #[validate(required.message("Pilih shift rekan."), invalid = "Shift tidak valid.", label = "Shift rekan")]
    pub colleague_entry_id: u64,
    #[validate(
        required.message("Isi alasannya."),
        max_length(300).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for SwapForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

#[laravel::input]
pub struct SwapAnswer {
    #[validate(required.message("Pilih setuju atau tidak."))]
    pub agree: bool,
}

impl ValidatesRequest for SwapAnswer {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

#[laravel::input]
pub struct MachineForm {
    #[validate(
        required.message("Isi nama mesin."),
        max_length(100).message("Nama paling banyak :max karakter."),
        label = "Nama mesin"
    )]
    pub name: String,
    #[validate(required.message("Pilih lokasinya."), invalid = "Lokasi tidak valid.", label = "Lokasi")]
    pub site_id: u64,
    /// Given for a machine that sends on its own.
    #[validate(max_length(40).message("Nomor seri paling banyak :max karakter."), label = "Nomor seri")]
    pub serial_number: Option<String>,
    #[validate(max_length(500).message("Daftar jaringan terlalu panjang."), label = "Jaringan yang diizinkan")]
    pub allowed_networks: Option<String>,
    pub reads_status: Option<bool>,
}

impl ValidatesRequest for MachineForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

#[laravel::input]
pub struct MachineSettingsForm {
    #[validate(max_length(40).message("Nomor seri paling banyak :max karakter."), label = "Nomor seri")]
    pub serial_number: Option<String>,
    #[validate(max_length(500).message("Daftar jaringan terlalu panjang."), label = "Jaringan yang diizinkan")]
    pub allowed_networks: Option<String>,
    pub reads_status: Option<bool>,
}

impl ValidatesRequest for MachineSettingsForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// What a machine that sends on its own says in the address it calls.
#[laravel::query]
pub struct DeviceQuery {
    #[serde(rename = "SN")]
    pub serial: Option<String>,
    pub table: Option<String>,
    #[serde(rename = "Stamp")]
    pub stamp: Option<String>,
}

#[laravel::input]
pub struct MachinePinForm {
    #[validate(max_length(20).message("PIN paling banyak :max karakter."), label = "PIN")]
    pub pin: Option<String>,
}

impl ValidatesRequest for MachinePinForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// A log exported from a machine at one place.
#[laravel::input]
pub struct MachineLogForm {
    #[validate(required.message("Pilih lokasi mesinnya."), invalid = "Lokasi tidak valid.", label = "Lokasi")]
    pub site_id: u64,
    #[validate(
        required.message("Pilih berkas log."),
        max_kilobytes(5120).message("Ukuran berkas paling besar 5 MB."),
        invalid = "Berkas tidak bisa dibaca.",
        label = "Berkas"
    )]
    pub file: UploadedFile,
    pub profile_id: Option<u64>,
    /// The column mapping as JSON, when it is said with the upload.
    #[validate(max_length(4000).message("Pemetaan kolom terlalu panjang."), label = "Pemetaan kolom")]
    pub mapping: Option<String>,
    #[validate(max_length(100).message("Nama paling banyak :max karakter."), label = "Nama profil")]
    pub save_as: Option<String>,
}

#[laravel::input]
pub struct MachineLogPreviewForm {
    #[validate(
        required.message("Pilih berkas log."),
        max_kilobytes(5120).message("Ukuran berkas paling besar 5 MB."),
        invalid = "Berkas tidak bisa dibaca.",
        label = "Berkas"
    )]
    pub file: UploadedFile,
}

impl ValidatesRequest for MachineLogPreviewForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

impl ValidatesRequest for MachineLogForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// What an adapter posts: the machine's recorded lines, with the offset of its clock.
#[derive(serde::Deserialize)]
pub struct MachineBatch {
    /// The platform's id of the tenant.
    pub tenant: String,
    pub punches: Vec<MachineLine>,
}

#[derive(serde::Deserialize)]
pub struct MachineLine {
    pub pin: String,
    pub at: String,
    /// Left out when the machine does not say.
    #[serde(default)]
    pub direction: Option<String>,
}

impl MachineBatch {
    pub const LARGEST: usize = 500;

    pub fn lines(&self) -> Vec<Result<Reading, (usize, ReadingFault)>> {
        self.punches
            .iter()
            .enumerate()
            .map(|(index, one)| {
                let reading = || {
                    let direction = match one.direction.as_deref().map(str::trim) {
                        None | Some("") => None,
                        Some(word) => Some(direction_of(word)?),
                    };

                    Some(Reading {
                        line: index + 1,
                        pin: one.pin.trim().to_owned(),
                        at: one.at.parse::<Timestamp>().ok()?,
                        direction,
                    })
                };

                reading().ok_or((index + 1, ReadingFault::Unreadable))
            })
            .collect()
    }
}

/// Withdrawing one's own request, with nothing to fill in but the tenant of the page.
#[laravel::input]
pub struct CorrectionRemoval {
    pub tenant: Option<String>,
}

impl ValidatesRequest for CorrectionRemoval {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// A clock-in or clock-out from another system. Its key comes in the `Idempotency-Key` header.
#[laravel::input]
pub struct ApiPunchForm {
    #[validate(
        required.message("Kirim posisi di field `latitude`."),
        min_value(-90).message("Posisi tidak valid."),
        max_value(90).message("Posisi tidak valid."),
        invalid = "Posisi tidak valid.",
        label = "Posisi"
    )]
    pub latitude: f64,
    #[validate(
        required.message("Kirim posisi di field `longitude`."),
        min_value(-180).message("Posisi tidak valid."),
        max_value(180).message("Posisi tidak valid."),
        invalid = "Posisi tidak valid.",
        label = "Posisi"
    )]
    pub longitude: f64,
    pub accuracy: Option<f64>,
    #[validate(
        required.message("Kirim foto di field `selfie`."),
        mimes("jpg", "png").message("Foto harus JPG atau PNG."),
        max_kilobytes(3072).message("Ukuran foto paling besar 3 MB."),
        invalid = "Kirim foto di field `selfie`.",
        label = "Selfie"
    )]
    pub selfie: UploadedFile,
    #[validate(max_length(300).message("Alasan paling banyak :max karakter."), label = "Alasan")]
    pub reason: Option<String>,
    /// The device reports that its location was made up.
    pub mocked: Option<bool>,
    /// The Wi-Fi the phone is on, when its system says.
    #[validate(max_length(64).message("Nama Wi-Fi terlalu panjang."), label = "Nama Wi-Fi")]
    pub wifi_ssid: Option<String>,
    #[validate(max_length(32).message("BSSID terlalu panjang."), label = "BSSID")]
    pub wifi_bssid: Option<String>,
    pub device_at: Option<String>,
    /// Kept on the device while there was no connection; `device_at` then says when.
    pub offline: Option<bool>,
}

impl ApiPunchForm {
    pub async fn command(self, direction: Direction, client_key: String, ip: IpAddr) -> laravel::Result<ClockCommand> {
        Ok(ClockCommand {
            direction,
            source: if self.offline.unwrap_or_default() {
                Source::Offline
            } else {
                Source::Api
            },
            point: Point {
                latitude: self.latitude,
                longitude: self.longitude,
            },
            accuracy_m: self.accuracy,
            mocked: self.mocked.unwrap_or_default(),
            connection: Connection::new(ip, self.wifi_ssid.as_deref(), self.wifi_bssid.as_deref()),
            kiosk: None,
            reason: self.reason,
            device_at: self.device_at.and_then(|at| at.parse::<Timestamp>().ok()),
            client_key,
            selfie: self.selfie.bytes().await?.to_vec(),
        })
    }
}

impl ValidatesRequest for ApiPunchForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        own_token(request).await
    }
}

/// A correction from another system. Evidence is attached in the browser.
#[laravel::input]
pub struct ApiCorrectionForm {
    #[validate(required.message("Isi tanggalnya."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub work_date: Date,
    pub entry_id: Option<u64>,
    pub clock_in: Option<String>,
    pub clock_out: Option<String>,
    #[validate(
        required.message("Isi alasannya."),
        max_length(500).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl From<ApiCorrectionForm> for CorrectionForm {
    fn from(sent: ApiCorrectionForm) -> Self {
        Self {
            work_date: sent.work_date,
            entry_id: sent.entry_id,
            clock_in: sent.clock_in,
            clock_out: sent.clock_out,
            reason: sent.reason,
            evidence: None,
        }
    }
}

impl ValidatesRequest for ApiCorrectionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        own_token(request).await
    }
}

/// A token acts for its owner alone, so there is no page whose tenant could be stale.
async fn own_token(request: &Request) -> laravel::Result<bool> {
    let workspace = request.extension::<Workspace>().or_abort(500)?;
    workspace.authorize(permission::SELF_VIEW).await?;

    Ok(true)
}

#[laravel::input]
pub struct HolidayForm {
    #[validate(required.message("Isi tanggal libur."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub day: Date,
    #[validate(
        required.message("Isi nama hari libur."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama"
    )]
    pub name: String,
}

impl ValidatesRequest for HolidayForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

#[laravel::input]
pub struct WorkWeekForm {
    #[validate(required.message("Pilih pola hari kerja."), label = "Pola hari kerja")]
    pub week_days: u8,
}

impl ValidatesRequest for WorkWeekForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// How many years punches are kept. Nothing sent means for good.
#[laravel::input]
pub struct RetentionForm {
    #[validate(
        min_value(2).message("Paling sedikit :min tahun."),
        max_value(50).message("Paling lama :max tahun."),
        label = "Lama penyimpanan"
    )]
    pub years: Option<u32>,
}

impl ValidatesRequest for RetentionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// Removing something of the setup, with nothing to fill in but the tenant of the page.
#[laravel::input]
pub struct SetupRemoval {
    pub tenant: Option<String>,
}

impl ValidatesRequest for SetupRemoval {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::ATTENDANCE_MANAGE).await
    }
}

/// What a report page is narrowed to.
#[laravel::query]
pub struct ReportQuery {
    pub date: Option<String>,
    /// `YYYY-MM`.
    pub month: Option<String>,
    pub site: Option<u64>,
    pub department: Option<String>,
}
