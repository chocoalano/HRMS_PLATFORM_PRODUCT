//! Where people clock in, when they are due, and what happened.

use laravel::validation::invalid;

use crate::domains::attendance::delivery::http::requests::{DecisionForm, SwapForm};
use crate::domains::attendance::delivery::http::responses::{
    CorrectionView, FlaggedPunchView, MyAttendanceView, ShiftOfferView, SwapBoardView, SwapView, WaitingRequestsView,
    entry_label,
};
use crate::domains::attendance::{
    CorrectionRefusal, DecisionRefusal, FaceRefusal, KioskRefusal, LogRefusal, MachineRefusal, MappingFault,
    NetworkFault, Ports as _, PunchRefusal, RosterRefusal, ShiftRefusal, SiteRefusal, SwapRefusal, ports,
    report_attendance, review_requests, swap_shifts,
};
use crate::domains::organization::{People as _, Ports as _};
use crate::shared::auth::access::permission;

/// Says on the form why it was not taken.
fn refuse_site(refusal: SiteRefusal) -> laravel::Result<()> {
    match refusal {
        SiteRefusal::NotFound => laravel::abort_unless(false, 404),
        SiteRefusal::NameTaken => invalid!(name => "Nama lokasi ini sudah dipakai."),
        SiteRefusal::UnknownBranch => invalid!(branch_id => "Cabang itu tidak ada."),
        SiteRefusal::HasPeople => {
            invalid!(site => "Masih ada karyawan yang ditugaskan di sini. Hentikan penugasannya lebih dulu.")
        }
        SiteRefusal::UnknownEmployee => {
            invalid!(employee_ids => "Ada karyawan yang tidak ditemukan atau sudah berhenti.")
        }
        SiteRefusal::Network(NetworkFault::Addresses) => {
            invalid!(allowed_networks => "Isi alamat IP atau blok CIDR, dipisah koma atau baris.")
        }
        SiteRefusal::Network(NetworkFault::Bssid(row)) => {
            invalid!(format!("wifi.{row}.bssid") => "BSSID berbentuk aa:bb:cc:dd:ee:ff.")
        }
        SiteRefusal::Network(NetworkFault::EmptyWifi(row)) => {
            invalid!(format!("wifi.{row}.ssid") => "Isi nama Wi-Fi atau BSSID.")
        }
    }
}

fn refuse_kiosk(refusal: KioskRefusal) -> laravel::Result<()> {
    match refusal {
        KioskRefusal::NotFound => laravel::abort_unless(false, 404),
        KioskRefusal::UnknownSite => invalid!(site_id => "Lokasi itu tidak ada atau sudah diarsipkan."),
        KioskRefusal::NoProvider => invalid!(
            face_policy => "Mencocokkan wajah perlu penyedia pengenalan wajah, dan belum ada yang dinyalakan."
        ),
    }
}

fn refuse_face(refusal: FaceRefusal) -> laravel::Result<()> {
    match refusal {
        FaceRefusal::UnknownEmployee => invalid!(employee_id => "Karyawan itu tidak ditemukan atau sudah berhenti."),
        FaceRefusal::NoProvider => {
            invalid!(photo => "Belum ada penyedia pengenalan wajah yang dinyalakan, jadi wajah belum bisa didaftarkan.")
        }
        FaceRefusal::NoConsent => invalid!(consent => "Centang bahwa karyawan sudah menyetujui wajahnya disimpan."),
        FaceRefusal::NoFace => invalid!(photo => "Wajah tidak terbaca di foto itu. Pilih foto lain yang jelas."),
        FaceRefusal::Unavailable => {
            invalid!(photo => "Penyedia pengenalan wajah tidak bisa dihubungi. Coba lagi nanti.")
        }
    }
}

fn refuse_shift(refusal: ShiftRefusal) -> laravel::Result<()> {
    match refusal {
        ShiftRefusal::NotFound => laravel::abort_unless(false, 404),
        ShiftRefusal::CodeTaken => invalid!(code => "Kode shift ini sudah dipakai."),
        ShiftRefusal::BadHours => {
            invalid!(starts => "Isi jam sebagai JJ:MM, dan jam mulai tidak sama dengan jam selesai.")
        }
    }
}

fn refuse_roster(refusal: RosterRefusal) -> laravel::Result<()> {
    match refusal {
        RosterRefusal::NotFound => laravel::abort_unless(false, 404),
        RosterRefusal::NotTheirs => laravel::abort_unless(false, 403),
        RosterRefusal::UnknownShift => invalid!(shift => "Shift itu tidak ada."),
        RosterRefusal::UnknownEmployee => {
            invalid!(employee_ids => "Ada karyawan yang tidak ditemukan atau sudah berhenti.")
        }
        RosterRefusal::BadPeriod => {
            invalid!(to => "Pilih rentang yang dimulai lebih dulu dan paling lama 62 hari.")
        }
        RosterRefusal::Overlap { employee, date } => {
            let message = format!(
                "{employee} sudah punya jadwal yang bentrok pada {date}. Hapus dulu jadwal itu; belum ada yang diubah."
            );
            invalid!(shift => message)
        }
        RosterRefusal::CopyOverlap { employee, date } => {
            let message = format!(
                "Dengan jam shift saat ini, jadwal {employee} pada {date} bentrok. Periksa jam shiftnya atau isi hari itu sendiri; belum ada yang disalin."
            );
            invalid!(shift => message)
        }
        RosterRefusal::Worked { employee, date } => {
            let message = format!("{employee} sudah absen pada {date}, jadwalnya tidak bisa diubah.");
            invalid!(shift => message)
        }
    }
}

fn refuse_punch(refusal: PunchRefusal) -> laravel::Result<()> {
    match punch_problem(refusal) {
        ("reason", message) => invalid!(reason => message),
        (_, message) => invalid!(punch => message),
    }
}

/// What to tell whoever sent a punch that was not taken, and by which field.
fn punch_problem(refusal: PunchRefusal) -> (&'static str, String) {
    let punch = |message: &str| ("punch", message.to_owned());
    match refusal {
        PunchRefusal::NotEmployee => punch("Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR."),
        PunchRefusal::NoSite => punch("Anda belum ditugaskan ke lokasi absensi mana pun. Hubungi HR."),
        PunchRefusal::Outside {
            site,
            distance_m,
            radius_m,
        } => (
            "reason",
            format!(
                "Anda berada {distance_m} m dari {site} (radius {radius_m} m). Bila memang harus absen dari sini, \
                 isi alasan lalu kirim lagi; absen itu akan ditinjau."
            ),
        ),
        PunchRefusal::OffNetwork { site, blocked: true } => (
            "punch",
            format!(
                "Absen di {site} hanya bisa dari jaringan kantor yang terdaftar. Sambungkan ke Wi-Fi atau \
                 jaringan kantor lalu coba lagi."
            ),
        ),
        PunchRefusal::OffNetwork { site, blocked: false } => (
            "reason",
            format!(
                "Anda tidak tersambung ke jaringan kantor yang terdaftar untuk {site}. Bila memang harus absen \
                 dengan jaringan ini, isi alasan lalu kirim lagi; absen itu akan ditinjau."
            ),
        ),
        PunchRefusal::AlreadyIn => punch("Anda sudah absen masuk. Absen pulang lebih dulu."),
        PunchRefusal::NotIn => punch("Belum ada absen masuk yang bisa ditutup."),
        PunchRefusal::TooEarly { opens } => ("punch", format!("Absen masuk baru dibuka pukul {opens}.")),
        PunchRefusal::NoDeviceTime => punch("Waktu absen tersimpan tidak terbaca. Ajukan koreksi absensi."),
        PunchRefusal::ClockAhead => punch("Jam perangkat lebih maju dari jam server. Ajukan koreksi absensi."),
        PunchRefusal::KeptTooLong => {
            punch("Sudah lewat 72 jam, absen tersimpan tidak bisa dikirim. Ajukan koreksi absensi.")
        }
    }
}

fn refuse_correction(refusal: CorrectionRefusal) -> laravel::Result<()> {
    match correction_problem(refusal) {
        ("clock_in", message) => invalid!(clock_in => message),
        ("clock_out", message) => invalid!(clock_out => message),
        ("entry_id", message) => invalid!(entry_id => message),
        (_, message) => invalid!(work_date => message),
    }
}

/// What to tell whoever asked for a correction that was not taken, and by which field.
fn correction_problem(refusal: CorrectionRefusal) -> (&'static str, &'static str) {
    match refusal {
        CorrectionRefusal::NotEmployee => (
            "work_date",
            "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.",
        ),
        CorrectionRefusal::OutOfReach => (
            "work_date",
            "Hanya hari ini sampai 31 hari ke belakang yang bisa dikoreksi.",
        ),
        CorrectionRefusal::NoTimes => ("clock_in", "Isi jam masuk, jam pulang, atau keduanya."),
        CorrectionRefusal::NotYet => ("clock_out", "Jam itu belum terjadi."),
        CorrectionRefusal::OutBeforeIn => ("clock_out", "Jam pulang harus sesudah jam masuk."),
        CorrectionRefusal::UnknownShift => ("work_date", "Shift itu tidak ada pada tanggal ini."),
        CorrectionRefusal::WhichShift => ("entry_id", "Hari itu punya lebih dari satu shift. Pilih shiftnya."),
        CorrectionRefusal::AlreadyWaiting => (
            "work_date",
            "Sudah ada koreksi yang menunggu untuk tanggal ini. Tarik dulu bila ingin mengganti.",
        ),
    }
}

/// The API's refusal of one field, which leaves the key free for the corrected call.
fn api_refusal(field: &str, message: impl Into<String>) -> crate::shared::events::idempotency::Answer {
    crate::shared::events::idempotency::refused(field, message)
}

async fn api_punch(
    workspace: crate::shared::tenancy::workspace::Workspace,
    headers: &laravel::axum::http::HeaderMap,
    form: crate::domains::attendance::delivery::http::requests::ApiPunchForm,
    direction: crate::domains::attendance::Direction,
    ip: std::net::IpAddr,
) -> laravel::Result<laravel::prelude::Response> {
    use crate::domains::attendance::delivery::http::responses::ApiPunchView;
    use crate::shared::events::idempotency::{self, Answer};

    let Some(key) = idempotency::key_of(headers) else {
        return Ok(idempotency::no_key());
    };
    // The key itself may be longer than the column, so the punch keeps what it hashes to.
    let client_key = idempotency::fingerprint("attendance client key", key.as_bytes());
    let command = form.command(direction, client_key, ip).await?;
    // Not the bytes of the body: a client that builds it again gets another multipart boundary.
    let asked = format!(
        "POST /attendance/clock {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        command.direction,
        command.source,
        command.point,
        command.accuracy_m,
        command.mocked,
        command.reason,
        command.device_at
    );
    let fingerprint = idempotency::fingerprint(&asked, &command.selfie);

    idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
        let ports = crate::domains::attendance::ports();
        let taken =
            crate::domains::attendance::record_punch::clock(&ports, &workspace.tenant, &workspace.user, command)
                .await?;

        Ok(match taken {
            Ok(punch) => Answer {
                status: 201,
                body: serde_json::json!({
                    "data": ApiPunchView::from(punch),
                    "correlation_id": crate::shared::events::correlation_id(),
                }),
            },
            Err(refusal) => {
                let (field, message) = punch_problem(refusal);
                api_refusal(field, message)
            }
        })
    })
    .await
}

fn refuse_decision(refusal: DecisionRefusal) -> laravel::Result<()> {
    match refusal {
        DecisionRefusal::NotFound => laravel::abort_unless(false, 404),
        DecisionRefusal::NotTheirs => laravel::abort_unless(false, 403),
        DecisionRefusal::Decided => invalid!(decision => "Permintaan ini sudah diputuskan."),
        DecisionRefusal::ReasonRequired => invalid!(note => "Tulis alasan penolakannya."),
    }
}

/// The field of the form the refusal is about, `answered` standing for the swap as a whole.
fn refuse_swap(refusal: SwapRefusal, answered: &str) -> laravel::Result<()> {
    let message = match refusal {
        SwapRefusal::NotFound => return laravel::abort_unless(false, 404),
        SwapRefusal::NotEmployee => "Akun Anda belum terhubung ke data karyawan yang masih bekerja.",
        SwapRefusal::NotTheirs => "Ini bukan bagian Anda untuk diputuskan.",
        SwapRefusal::Departed => "Salah satu dari keduanya sudah tidak aktif. Tolak permintaannya.",
        SwapRefusal::NotWaiting => "Permintaan ini sudah tidak menunggu.",
        SwapRefusal::UnknownEntry => "Pilih shift Anda sendiri yang akan datang.",
        SwapRefusal::NotColleague => "Pilih shift rekan satu departemen yang punya akun.",
        SwapRefusal::Started => "Salah satu shift sudah dimulai atau sudah berubah di jadwal.",
        SwapRefusal::Worked => "Salah satu dari dua hari itu sudah ada absennya.",
        SwapRefusal::Same => "Kedua shift sama persis, tidak ada yang berubah.",
        SwapRefusal::Overlap => "Setelah ditukar ada jadwal yang bentrok.",
        SwapRefusal::OnLeave => "Salah satu dari Anda sedang cuti pada hari yang akan diambil.",
        SwapRefusal::Busy => "Salah satu shift sudah ada di permintaan tukar lain.",
        SwapRefusal::ReasonRequired => invalid!(note => "Tulis alasan penolakannya."),
    };
    // A new request says which of the two shifts is wrong.
    let field = match (answered, refusal) {
        ("", SwapRefusal::UnknownEntry | SwapRefusal::Busy | SwapRefusal::NotEmployee) => "entry_id",
        ("", _) => "colleague_entry_id",
        (whole, _) => whole,
    };

    invalid!(String::from(field) => message)
}

type Workspace = crate::shared::tenancy::workspace::Workspace;

async fn my_day(workspace: &Workspace) -> laravel::Result<MyAttendanceView> {
    workspace.authorize(permission::SELF_VIEW).await?;
    let mine = report_attendance::mine(&ports(), workspace.scope(), workspace.user.id).await?;

    Ok(MyAttendanceView::from(mine))
}

async fn swap_board(workspace: &Workspace) -> laravel::Result<SwapBoardView> {
    workspace.authorize(permission::SELF_VIEW).await?;
    let board = swap_shifts::board(&ports(), workspace.scope(), &workspace.user).await?;
    let shifts = board.shifts;

    Ok(SwapBoardView {
        can_ask: board.can_ask,
        mine: board
            .mine
            .into_iter()
            .map(|one| ShiftOfferView::of(one, &shifts))
            .collect(),
        theirs: board
            .theirs
            .into_iter()
            .map(|one| ShiftOfferView::of(one, &shifts))
            .collect(),
        swaps: board
            .swaps
            .into_iter()
            .map(|(one, can_answer, can_cancel)| SwapView::of(one, &shifts, can_answer, can_cancel))
            .collect(),
    })
}

async fn waiting_requests(workspace: &Workspace) -> laravel::Result<WaitingRequestsView> {
    let ports = ports();
    let reviewer = reviewer(&ports, workspace).await?;
    let queue = review_requests::queue(&ports, workspace.scope(), &reviewer).await?;
    let (swaps, swap_shifts_named) = swap_shifts::queue(&ports, workspace.scope(), &reviewer).await?;
    let people = ports.organization().people().all(workspace.scope()).await?;
    let name = |id: u64| {
        people
            .iter()
            .find(|person| person.id == id)
            .map_or_else(String::new, |person| person.name.clone())
    };

    Ok(WaitingRequestsView {
        corrections: queue
            .corrections
            .into_iter()
            .map(|one| {
                let who = name(one.correction.employee_id);
                let shift = one.entry.as_ref().and_then(|entry| entry_label(entry, &queue.shifts));

                CorrectionView::of(one.correction, who, shift, one.zone)
            })
            .collect(),
        shift_swaps: swaps
            .into_iter()
            .map(|one| SwapView::of(one, &swap_shifts_named, false, false))
            .collect(),
        punches: queue
            .punches
            .into_iter()
            .map(|one| {
                let who = name(one.employee_id);
                let site = queue.sites.iter().find(|site| site.id == one.site_id);

                FlaggedPunchView::of(one, who, site)
            })
            .collect(),
    })
}

async fn ask_swap(workspace: &Workspace, form: &SwapForm) -> laravel::Result<()> {
    let asked = swap_shifts::ask(
        &ports(),
        &workspace.tenant,
        &workspace.user,
        form.entry_id,
        form.colleague_entry_id,
        &form.reason,
    )
    .await?;
    match asked {
        Ok(()) => Ok(()),
        Err(refusal) => refuse_swap(refusal, ""),
    }
}

async fn answer_swap(workspace: &Workspace, id: u64, agree: bool) -> laravel::Result<()> {
    match swap_shifts::answer(&ports(), &workspace.tenant, &workspace.user, id, agree).await? {
        Ok(()) => Ok(()),
        Err(refusal) => refuse_swap(refusal, "swap"),
    }
}

async fn cancel_swap(workspace: &Workspace, id: u64) -> laravel::Result<()> {
    match swap_shifts::cancel(&ports(), &workspace.tenant, &workspace.user, id).await? {
        Ok(()) => Ok(()),
        Err(refusal) => refuse_swap(refusal, "swap"),
    }
}

async fn decide_swap(workspace: &Workspace, id: u64, form: &DecisionForm) -> laravel::Result<()> {
    let ports = ports();
    let reviewer = reviewer(&ports, workspace).await?;
    let decided = swap_shifts::decide(
        &ports,
        &workspace.tenant,
        &workspace.user,
        &reviewer,
        id,
        form.approved,
        form.note.as_deref(),
    )
    .await?;
    match decided {
        Ok(()) => Ok(()),
        Err(refusal) => refuse_swap(refusal, "decision"),
    }
}

async fn decide_correction(workspace: &Workspace, id: u64, form: &DecisionForm) -> laravel::Result<()> {
    let ports = ports();
    let reviewer = reviewer(&ports, workspace).await?;
    let decided = review_requests::decide_correction(
        &ports,
        &workspace.tenant,
        &workspace.user,
        &reviewer,
        id,
        form.approved,
        form.note.as_deref(),
    )
    .await?;
    match decided {
        Ok(()) => Ok(()),
        Err(refusal) => refuse_decision(refusal),
    }
}

async fn review_punch(workspace: &Workspace, id: u64, form: &DecisionForm) -> laravel::Result<()> {
    let ports = ports();
    let reviewer = reviewer(&ports, workspace).await?;
    let reviewed = review_requests::review_punch(
        &ports,
        &workspace.tenant,
        &workspace.user,
        &reviewer,
        id,
        form.approved,
        form.note.as_deref(),
    )
    .await?;
    match reviewed {
        Ok(()) => Ok(()),
        Err(refusal) => refuse_decision(refusal),
    }
}

async fn withdraw_correction(workspace: &Workspace, id: u64) -> laravel::Result<()> {
    match review_requests::withdraw(&ports(), &workspace.tenant, &workspace.user, id).await? {
        Ok(()) => Ok(()),
        Err(refusal) => refuse_decision(refusal),
    }
}

pub mod swaps {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::{CorrectionRemoval, SwapAnswer, SwapForm};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let board = super::swap_board(&workspace).await?;

        Ok(inertia::render(
            "attendance-swaps/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can_ask => board.can_ask,
                mine => board.mine,
                theirs => board.theirs,
                swaps => board.swaps,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<SwapForm>) -> laravel::Result<Redirect> {
        super::ask_swap(&workspace, &form).await?;
        inertia::flash("toast", "Permintaan tukar dikirim ke rekan Anda.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<SwapAnswer>,
    ) -> laravel::Result<Redirect> {
        super::answer_swap(&workspace, id, form.agree).await?;
        inertia::flash(
            "toast",
            if form.agree {
                "Disetujui. Menunggu keputusan atasan."
            } else {
                "Ajakan tukar ditolak."
            },
        )?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<CorrectionRemoval>,
    ) -> laravel::Result<Redirect> {
        super::cancel_swap(&workspace, id).await?;
        inertia::flash("toast", "Permintaan tukar dibatalkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod swap_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::DecisionForm;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Redirect> {
        super::decide_swap(&workspace, id, &form).await?;
        inertia::flash(
            "toast",
            if form.approved {
                "Tukar shift disetujui. Jadwal sudah diubah."
            } else {
                "Tukar shift ditolak."
            },
        )?;

        Ok(Redirect::back().status(303))
    }
}

fn refuse_machine(refusal: MachineRefusal) -> laravel::Result<()> {
    match refusal {
        MachineRefusal::UnknownSite => invalid!(site_id => "Lokasi itu tidak ada."),
        MachineRefusal::UnknownEmployee => laravel::abort_unless(false, 404),
        MachineRefusal::PinTaken => invalid!(pin => "PIN ini sudah dipakai karyawan lain."),
        MachineRefusal::BadSerial => {
            invalid!(serial_number => "Nomor seri berisi 4 sampai 40 huruf, angka, - atau _, tanpa spasi.")
        }
        MachineRefusal::SerialTaken => invalid!(serial_number => "Nomor seri ini sudah terdaftar."),
        MachineRefusal::BadNetworks => {
            invalid!(allowed_networks => "Isi alamat IP atau rentang CIDR, dipisah koma. Contoh: 203.0.113.0/24.")
        }
    }
}

fn refuse_log(refusal: LogRefusal) -> laravel::Result<()> {
    match refusal {
        LogRefusal::UnknownSite => invalid!(site_id => "Lokasi itu tidak ada."),
        LogRefusal::UnknownProfile => invalid!(profile_id => "Profil pemetaan itu tidak ada."),
        LogRefusal::Unreadable(message) => invalid!(file => message),
        LogRefusal::TooManyRows => {
            invalid!(file => "Satu berkas paling banyak 20.000 baris. Bagi menjadi beberapa berkas.")
        }
        LogRefusal::Mapping(MappingFault::NamedWithoutHeader) => {
            invalid!(mapping => "Kolom disebut dengan nama, tetapi berkas dianggap tanpa baris judul.")
        }
        LogRefusal::Mapping(MappingFault::NoSuchColumn(name)) => {
            invalid!(mapping => format!("Kolom \"{name}\" tidak ada di berkas."))
        }
    }
}

pub mod machines {
    use laravel::inertia;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::{MachineForm, MachineSettingsForm, SetupRemoval};
    use crate::domains::attendance::{MachineSettings, machine_punches, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<MachineForm>) -> laravel::Result<Redirect> {
        let settings = MachineSettings {
            serial: form.serial_number.unwrap_or_default(),
            networks: form.allowed_networks.unwrap_or_default(),
            reads_status: form.reads_status.unwrap_or_default(),
        };
        let registered = machine_punches::register(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            &form.name,
            form.site_id,
            &settings,
        )
        .await?;
        match registered {
            // A machine that sends on its own signs nothing, so there is no key to copy.
            Ok(machine) if machine.push.is_some() => inertia::flash("toast", "Mesin ditambahkan.")?,
            // Shown this once; afterwards only the machine itself has it.
            Ok(machine) => {
                inertia::flash("machine_secret", json!({ "id": machine.id, "secret": machine.secret }))?;
                inertia::flash("toast", "Mesin ditambahkan. Salin kuncinya sekarang.")?;
            }
            Err(refusal) => super::refuse_machine(refusal)?,
        }

        Ok(Redirect::to("/attendance/setup").status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<MachineSettingsForm>,
    ) -> laravel::Result<Redirect> {
        let settings = MachineSettings {
            serial: form.serial_number.unwrap_or_default(),
            networks: form.allowed_networks.unwrap_or_default(),
            reads_status: form.reads_status.unwrap_or_default(),
        };
        match machine_punches::configure(&ports(), &workspace.tenant, &workspace.user, id, &settings).await? {
            Ok(found) => laravel::abort_unless(found, 404)?,
            Err(refusal) => super::refuse_machine(refusal)?,
        }
        inertia::flash("toast", "Pengaturan mesin disimpan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let retired = machine_punches::retire(&ports(), &workspace.tenant, &workspace.user, id).await?;
        laravel::abort_unless(retired, 404)?;
        inertia::flash("toast", "Mesin dicabut.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod machine_resends {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::SetupRemoval;
    use crate::domains::attendance::{machine_punches, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let asked = machine_punches::resend(&ports(), &workspace.tenant, &workspace.user, id).await?;
        laravel::abort_unless(asked, 404)?;
        inertia::flash("toast", "Mesin akan diminta mengirim ulang lognya.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

/// What machines that send on their own call. They have no account and sign nothing.
pub mod devices {
    use laravel::prelude::*;
    use laravel::rate_limit::{self, Limit};

    use crate::domains::attendance::delivery::http::requests::DeviceQuery;
    use crate::domains::attendance::device_push::{self, Call};
    use crate::domains::attendance::{Directory as _, Ports, is_serial, ports};
    use crate::shared::auth::client;
    use crate::shared::tenancy;

    pub async fn greeting(Query(query): Query<DeviceQuery>, request: Request) -> laravel::Result<Response> {
        answer(&query, &request, Call::Greeting).await
    }

    pub async fn table(Query(query): Query<DeviceQuery>, request: Request) -> laravel::Result<Response> {
        let call = Call::Table {
            name: query.table.as_deref().unwrap_or_default(),
            stamp: query.stamp.as_deref(),
            body: request.content().map(AsRef::as_ref).unwrap_or_default(),
        };

        answer(&query, &request, call).await
    }

    pub async fn poll(Query(query): Query<DeviceQuery>, request: Request) -> laravel::Result<Response> {
        answer(&query, &request, Call::Poll).await
    }

    pub async fn result(Query(query): Query<DeviceQuery>, request: Request) -> laravel::Result<Response> {
        answer(&query, &request, Call::Result).await
    }

    /// The same answer for a serial nobody entered, a machine that was retired and a caller from
    /// the wrong network. A machine that is refused keeps its log and tries again.
    async fn answer(query: &DeviceQuery, request: &Request, call: Call<'_>) -> laravel::Result<Response> {
        let serial = query.serial.as_deref().unwrap_or_default();
        if !is_serial(serial) {
            return Ok(refused(serial));
        }
        let from = client::ip_of(request);
        // Counted with the caller's address, so that knowing a serial is not enough to shut the
        // real machine out.
        rate_limit::attempt(&format!("iclock:{serial}:{from}"), Limit::per_minute(240)).await??;
        let Some((tenant, machine_id)) = ports().directory().owner(serial).await? else {
            return Ok(refused(serial));
        };
        tenancy::run(&tenant, async || {
            match device_push::answer(&ports(), &tenant, machine_id, serial, from, call).await? {
                Some(Ok(text)) => Ok(text.into_response()),
                Some(Err(_)) => Ok("ERROR".into_response().with_status(409)),
                None => Ok(refused(serial)),
            }
        })
        .await
    }

    fn refused(serial: &str) -> Response {
        let serial: String = serial.chars().filter(char::is_ascii_graphic).take(40).collect();
        tracing::warn!(serial, "attendance machine refused");

        "FORBIDDEN".into_response().with_status(403)
    }
}

pub mod machine_pins {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::MachinePinForm;
    use crate::domains::attendance::{machine_punches, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(employee): Params<u64>,
        Valid(form): Valid<MachinePinForm>,
    ) -> laravel::Result<Redirect> {
        let pin = form.pin.unwrap_or_default();
        let saved = machine_punches::set_pin(&ports(), &workspace.tenant, &workspace.user, employee, &pin).await?;
        if let Err(refusal) = saved {
            super::refuse_machine(refusal)?;
        }
        inertia::flash("toast", "PIN disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod machine_logs {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::attendance::delivery::http::requests::MachineLogForm;
    use crate::domains::attendance::delivery::http::responses::TakenView;
    use crate::domains::attendance::import_machine_log::{self, Layout};
    use crate::domains::attendance::ports;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<MachineLogForm>) -> laravel::Result<Redirect> {
        let layout = match (form.mapping.as_deref(), form.profile_id) {
            (Some(mapping), _) => {
                let Ok(mapping) = serde_json::from_str(mapping) else {
                    invalid!(mapping => "Pemetaan kolom tidak bisa dibaca.");
                };
                Layout::Mapped {
                    mapping,
                    save_as: form.save_as,
                }
            }
            (None, Some(id)) => Layout::Profile(id),
            (None, None) => Layout::Plain,
        };
        let contents = form.file.bytes().await?;
        let taken = import_machine_log::import(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            form.site_id,
            &contents,
            layout,
        )
        .await?;
        match taken {
            Ok(taken) => inertia::flash("machine_import", TakenView::from(taken))?,
            Err(refusal) => super::refuse_log(refusal)?,
        }

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod machine_log_previews {
    use laravel::inertia;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::MachineLogPreviewForm;
    use crate::domains::attendance::import_machine_log;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(_: Workspace, Valid(form): Valid<MachineLogPreviewForm>) -> laravel::Result<Redirect> {
        let contents = form.file.bytes().await?;
        match import_machine_log::preview(&contents) {
            Ok(rows) => inertia::flash("machine_preview", json!({ "rows": rows }))?,
            Err(refusal) => super::refuse_log(refusal)?,
        }

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod machine_log_profiles {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::SetupRemoval;
    use crate::domains::attendance::{import_machine_log, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let removed = import_machine_log::remove_profile(&ports(), &workspace.tenant, &workspace.user, id).await?;
        laravel::abort_unless(removed, 404)?;
        inertia::flash("toast", "Profil pemetaan dihapus.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod api_machine_punches {
    //! What a machine's adapter sends. It has no account: nothing is believed unless it is signed
    //! with the machine's own secret and is recent.

    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::MachineBatch;
    use crate::domains::attendance::delivery::http::responses::TakenView;
    use crate::domains::attendance::{MachineRepository as _, Ports, machine_punches, ports};
    use crate::shared::errors::api_error;
    use crate::shared::events::{hmac_hex, same_signature};
    use crate::shared::tenancy::{self, TenantScope};

    /// Seconds a request may take to arrive, or the adapter's clock be off.
    const TOLERANCE: u64 = 300;

    pub async fn store(Params(id): Params<u64>, request: Request) -> laravel::Result<Response> {
        let header = |name: &str| request.header(name).unwrap_or_default().to_owned();
        let at = header("x-hrms-timestamp");
        let content: &[u8] = request.content().map(AsRef::as_ref).unwrap_or_default();
        let recent = at
            .parse::<i64>()
            .is_ok_and(|at| laravel::now().timestamp().as_second().abs_diff(at) <= TOLERANCE);
        let Ok(batch) = serde_json::from_slice::<MachineBatch>(content) else {
            return Ok(api_error(422, "validation_failed", "Isi permintaan tidak bisa dibaca."));
        };
        if batch.punches.len() > MachineBatch::LARGEST {
            return Ok(api_error(
                422,
                "validation_failed",
                "Kirim paling banyak 500 absen sekaligus.",
            ));
        }
        let ports_of_all = ports();
        let tenant = ports_of_all.outreach_tenant(&batch.tenant).await?;
        let (Some(tenant), true) = (tenant, recent) else {
            return Ok(refused());
        };

        tenancy::run(&tenant, async || {
            let ports = ports();
            let scope = TenantScope::of(&tenant);
            let found = ports.machines().find(scope, id).await?;
            let Some(machine) = found.filter(|machine| !machine.archived) else {
                return Ok(refused());
            };
            let mut signed = format!("{at}.").into_bytes();
            signed.extend_from_slice(content);
            if !same_signature(&hmac_hex(&machine.secret, &signed), &header("x-hrms-signature")) {
                return Ok(refused());
            }
            ports.machines().seen(scope, id).await?;
            let lines = batch.lines();
            match machine_punches::take(&ports, &tenant, None, machine.site_id, lines).await? {
                Ok(taken) => Ok(Json(TakenView::from(taken)).into_response()),
                Err(_) => Ok(api_error(409, "conflict", "Lokasi mesin ini sudah diarsipkan.")),
            }
        })
        .await
    }

    /// The same answer for an unknown machine and a wrong signature, so that neither is told apart.
    fn refused() -> Response {
        api_error(401, "unauthenticated", "Tanda tangan mesin tidak berlaku.")
    }
}

/// What a kiosk calls. It has no account: its own token, kept only as a hash, admits it.
pub mod api_kiosk {
    use laravel::prelude::*;
    use laravel::rate_limit::{self, Limit};

    use crate::domains::attendance::delivery::http::responses::KioskView;
    use crate::domains::attendance::{Kiosk, KioskDirectory as _, KioskRepository as _, Ports as _, ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::{self, Tenant, TenantScope};

    /// The same answer for a token nobody holds, one that was replaced and a kiosk that was retired.
    fn refused() -> Response {
        api_error(401, "unauthenticated", "Token kiosk tidak berlaku.")
    }

    /// Runs `work` for the kiosk the request's token belongs to, inside its company's database.
    pub(super) async fn admitted(
        request: &Request,
        work: impl AsyncFnOnce(Tenant, Kiosk) -> laravel::Result<Response>,
    ) -> laravel::Result<Response> {
        let token = request
            .header("authorization")
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|token| token.starts_with("hkd_") && token.len() <= 64);
        let Some(token) = token else {
            return Ok(refused());
        };
        let Some((tenant, id)) = ports().kiosk_directory().owner(token).await? else {
            return Ok(refused());
        };

        tenancy::run(&tenant, async || {
            let found = ports().kiosks().find(TenantScope::of(&tenant), id).await?;
            let Some(kiosk) = found.filter(|kiosk| !kiosk.archived) else {
                return Ok(refused());
            };
            rate_limit::attempt(&format!("kiosk:{}:{}", tenant.id, kiosk.id), Limit::per_minute(120)).await??;

            work(tenant.clone(), kiosk).await
        })
        .await
    }

    /// Who the kiosk is and where, which also tells that its token still works.
    pub async fn show(request: Request) -> laravel::Result<Response> {
        admitted(&request, async |tenant, kiosk| {
            ports().kiosks().seen(TenantScope::of(&tenant), kiosk.id).await?;

            Ok(api_data(KioskView::list(vec![kiosk]).into_iter().next()))
        })
        .await
    }
}

pub mod api_kiosk_punches {
    use laravel::prelude::*;
    use laravel::rate_limit::{self, Limit};

    use crate::domains::attendance::delivery::http::requests::KioskTapForm;
    use crate::domains::attendance::delivery::http::responses::KioskPunchView;
    use crate::domains::attendance::kiosk_punch::{self, Tap};
    use crate::domains::attendance::{Identifier, TapRefusal, ports};
    use crate::shared::auth::client;
    use crate::shared::errors::api_error;
    use crate::shared::events::idempotency;

    pub async fn store(request: Request) -> laravel::Result<Response> {
        super::api_kiosk::admitted(&request, async |tenant, kiosk| {
            let key = request
                .header("idempotency-key")
                .map(str::trim)
                .filter(|key| (16..=255).contains(&key.len()));
            let Some(key) = key else {
                return Ok(idempotency::no_key());
            };
            let form = request.validate::<KioskTapForm>().await?;
            let Some(who) = form.who() else {
                return Ok(api_error(
                    422,
                    "validation_failed",
                    "Kirim tepat satu dari `pin` atau `code`.",
                ));
            };
            let (label, secret) = match who {
                Identifier::Pin(pin) => ("pin", pin),
                Identifier::Code(code) => ("code", code),
            };
            // Counted by who is claimed, so that guessing one PIN cannot go on all minute.
            let claimed = idempotency::fingerprint("kiosk identifier", secret.as_bytes());
            let guesses = format!("kiosk-id:{}:{}:{claimed}", tenant.id, kiosk.id);
            rate_limit::attempt(&guesses, Limit::per_minute(10)).await??;

            let photo = form.photo.bytes().await?.to_vec();
            let client_key = idempotency::fingerprint("attendance client key", key.as_bytes());
            let direction = form.direction();
            let asked = format!("POST /kiosk/punches {label} {direction:?}");
            let fingerprint = idempotency::fingerprint(&format!("{asked} {secret}"), &photo);
            let from = client::ip_of(&request);

            idempotency::once(&tenant, &format!("kiosk:{}", kiosk.id), key, fingerprint, async || {
                let tap = Tap {
                    who,
                    photo,
                    direction,
                    client_key,
                    from,
                };

                Ok(match kiosk_punch::tap(&ports(), &tenant, &kiosk, tap).await? {
                    Ok(tapped) => idempotency::done(201, KioskPunchView::from(tapped)),
                    Err(TapRefusal::Unknown) => super::api_refusal("identifier", "PIN atau kode tidak dikenal."),
                    Err(TapRefusal::NoFace) => super::api_refusal(
                        "photo",
                        "Wajah tidak terlihat di foto. Ambil foto lagi dengan wajah menghadap kamera.",
                    ),
                    Err(TapRefusal::Punch(refusal)) => {
                        let (field, message) = super::punch_problem(refusal);
                        super::api_refusal(field, message)
                    }
                })
            })
            .await
        })
        .await
    }
}

pub mod api_kiosk_codes {
    //! The code someone's phone shows to a kiosk, in place of a PIN.

    use laravel::prelude::*;

    use crate::domains::attendance::{kiosk_punch, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let Some((code, until)) = kiosk_punch::code_for(&ports(), &workspace.tenant, &workspace.user).await? else {
            return Ok(api_error(
                403,
                "forbidden",
                "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.",
            ));
        };

        Ok(api_data(
            serde_json::json!({ "code": code, "expires_at": until.to_string() }),
        ))
    }
}

pub mod kiosks {
    use laravel::inertia;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::{KioskChangeForm, KioskForm, SetupRemoval};
    use crate::domains::attendance::{manage_kiosks, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<KioskForm>) -> laravel::Result<Redirect> {
        let policy = form.policy();
        let issued = manage_kiosks::register(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            &form.name,
            form.site_id,
            policy,
        )
        .await?;
        match issued {
            // Shown this once; afterwards only the kiosk itself has it.
            Ok(issued) => {
                inertia::flash(
                    "kiosk_token",
                    json!({ "id": issued.kiosk.id, "name": issued.kiosk.name, "token": issued.token }),
                )?;
                inertia::flash("toast", "Kiosk ditambahkan. Salin tokennya sekarang.")?;
            }
            Err(refusal) => super::refuse_kiosk(refusal)?,
        }

        Ok(Redirect::to("/attendance/setup").status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<KioskChangeForm>,
    ) -> laravel::Result<Redirect> {
        let changed = manage_kiosks::change(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            id,
            &form.name,
            form.policy(),
        )
        .await?;
        if let Err(refusal) = changed {
            super::refuse_kiosk(refusal)?;
        }
        inertia::flash("toast", "Kiosk disimpan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let retired = manage_kiosks::retire(&ports(), &workspace.tenant, &workspace.user, id).await?;
        laravel::abort_unless(retired, 404)?;
        inertia::flash("toast", "Kiosk diarsipkan. Tokennya tidak berlaku lagi.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod kiosk_tokens {
    use laravel::inertia;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::SetupRemoval;
    use crate::domains::attendance::{manage_kiosks, ports};
    use crate::shared::tenancy::workspace::Workspace;

    /// A new token, for a kiosk whose own was lost or leaked. The old one stops working now.
    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        match manage_kiosks::renew(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(token) => {
                inertia::flash("kiosk_token", json!({ "id": id, "name": "", "token": token }))?;
                inertia::flash("toast", "Token baru dibuat. Yang lama tidak berlaku lagi.")?;
            }
            Err(refusal) => super::refuse_kiosk(refusal)?,
        }

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod faces {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::{FaceForm, SetupRemoval};
    use crate::domains::attendance::{manage_faces, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<FaceForm>) -> laravel::Result<Redirect> {
        let photo = form.photo.bytes().await?;
        let kept = manage_faces::enroll(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            form.employee_id,
            &photo,
            form.consent.unwrap_or_default(),
        )
        .await?;
        if let Err(refusal) = kept {
            super::refuse_face(refusal)?;
        }
        inertia::flash("toast", "Wajah acuan disimpan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(employee_id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let removed = manage_faces::remove(&ports(), &workspace.tenant, &workspace.user, employee_id).await?;
        laravel::abort_unless(removed, 404)?;
        inertia::flash("toast", "Wajah acuan dihapus.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod setup {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::Request;

    use laravel::time::civil::date;

    use crate::domains::attendance::delivery::http::responses::{
        AssignmentView, BranchChoice, EnrolledFaceView, HolidayView, KioskView, LogProfileView, MachineView,
        PersonChoice, PinView, ShiftView, SiteView,
    };
    use crate::domains::attendance::{
        BiometricVerificationProvider as _, FaceRepository as _, KioskRepository as _, MachineRepository as _, Ports,
        SiteRepository as _, manage_calendar, manage_shifts, manage_sites, ports, purge_old,
    };
    use crate::domains::organization::{People as _, Ports as _, manage_structure};
    use crate::shared::auth::access::permission;
    use crate::shared::auth::client;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, request: Request) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::ATTENDANCE_MANAGE).await?;
        let ports = ports();
        let (sites, assignments) = manage_sites::overview(&ports, workspace.scope()).await?;
        let people = ports.organization().people().all(workspace.scope()).await?;
        let branches = manage_structure::branches(ports.organization()).await?;
        let company_networks = ports.sites().company_networks(workspace.scope()).await?;
        let machines = ports.machines().machines(workspace.scope()).await?;
        let kiosks = ports.kiosks().kiosks(workspace.scope()).await?;
        let faces = ports.faces().all(workspace.scope()).await?;
        let log_profiles = ports.machines().profiles(workspace.scope()).await?;
        let pins = ports.machines().pins(workspace.scope()).await?;
        let shifts = manage_shifts::list(&ports, workspace.scope()).await?;
        let year = crate::shared::tenancy::today().year();
        let calendar =
            manage_calendar::calendar(&ports, workspace.scope(), date(year - 1, 1, 1), date(year + 1, 12, 31)).await?;

        Ok(inertia::render(
            "attendance-setup/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                sites => sites.into_iter().map(SiteView::from).collect::<Vec<_>>(),
                company_networks => company_networks,
                // So that whoever fills the lists can see what the server calls their own.
                your_ip => client::ip_of(&request).to_string(),
                shifts => shifts.into_iter().map(ShiftView::from).collect::<Vec<_>>(),
                people => PersonChoice::here(&people),
                assignments => AssignmentView::list(assignments, &people),
                branches => branches.into_iter().map(BranchChoice::from).collect::<Vec<_>>(),
                machines => MachineView::list(machines, &pins),
                kiosks => KioskView::list(kiosks),
                faces => EnrolledFaceView::list(faces, &people),
                face_provider => ports.biometrics().name(),
                machine_pins => PinView::list(pins, &people),
                log_profiles => log_profiles.into_iter().map(LogProfileView::from).collect::<Vec<_>>(),
                week_days => calendar.week_days,
                holidays => calendar.holidays.into_iter().map(HolidayView::from).collect::<Vec<_>>(),
                retention => serde_json::json!({ "years": purge_old::punch_years(workspace.scope()).await? }),
            },
        ))
    }
}

pub mod company_networks {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::CompanyNetworksForm;
    use crate::domains::attendance::{manage_sites, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<CompanyNetworksForm>) -> laravel::Result<Redirect> {
        let addresses = form.allowed_networks.unwrap_or_default();
        let kept =
            manage_sites::keep_company_networks(&ports(), &workspace.tenant, &workspace.user, &addresses).await?;
        if let Err(refusal) = kept {
            super::refuse_site(refusal)?;
        }
        inertia::flash("toast", "Daftar IP perusahaan disimpan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod retention {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::RetentionForm;
    use crate::domains::attendance::{ports, purge_old};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<RetentionForm>) -> laravel::Result<Redirect> {
        purge_old::keep_punches(&ports(), &workspace.tenant, &workspace.user, form.years).await?;
        inertia::flash("toast", "Lama penyimpanan absen disimpan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod holidays {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::attendance::delivery::http::requests::{HolidayForm, SetupRemoval};
    use crate::domains::attendance::{manage_calendar, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<HolidayForm>) -> laravel::Result<Redirect> {
        let added =
            manage_calendar::add_holiday(&ports(), &workspace.tenant, &workspace.user, form.day, &form.name).await?;
        if added.is_err() {
            invalid!(day => "Tanggal ini sudah tercatat sebagai hari libur.");
        }
        inertia::flash("toast", "Hari libur ditambahkan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let removed = manage_calendar::remove_holiday(&ports(), &workspace.tenant, &workspace.user, id).await?;
        laravel::abort_unless(removed, 404)?;
        inertia::flash("toast", "Hari libur dihapus.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod work_week {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::attendance::delivery::http::requests::WorkWeekForm;
    use crate::domains::attendance::{manage_calendar, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<WorkWeekForm>) -> laravel::Result<Redirect> {
        let saved =
            manage_calendar::set_week_days(&ports(), &workspace.tenant, &workspace.user, form.week_days).await?;
        if saved.is_err() {
            invalid!(week_days => "Pilih 5 atau 6 hari kerja.");
        }
        inertia::flash("toast", "Pola hari kerja disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod sites {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::{SetupRemoval, SiteForm};
    use crate::domains::attendance::{manage_sites, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<SiteForm>) -> laravel::Result<Redirect> {
        save(workspace, None, form).await
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<SiteForm>,
    ) -> laravel::Result<Redirect> {
        save(workspace, Some(id), form).await
    }

    async fn save(workspace: Workspace, id: Option<u64>, form: SiteForm) -> laravel::Result<Redirect> {
        let saved = manage_sites::save(&ports(), &workspace.tenant, &workspace.user, id, form.details()).await?;
        if let Err(refusal) = saved {
            super::refuse_site(refusal)?;
        }
        inertia::flash("toast", "Lokasi disimpan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let archived = manage_sites::archive(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = archived {
            super::refuse_site(refusal)?;
        }
        inertia::flash("toast", "Lokasi diarsipkan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod site_assignments {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::{AssignmentForm, SetupRemoval};
    use crate::domains::attendance::{manage_sites, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<AssignmentForm>) -> laravel::Result<Redirect> {
        let assigned = manage_sites::assign(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            &form.employee_ids,
            form.site_id,
            form.flexible.unwrap_or_default(),
            form.starts_on,
        )
        .await?;
        if let Err(refusal) = assigned {
            super::refuse_site(refusal)?;
        }
        inertia::flash("toast", "Karyawan ditugaskan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let ended = manage_sites::unassign(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = ended {
            super::refuse_site(refusal)?;
        }
        inertia::flash("toast", "Penugasan dihentikan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

pub mod shifts {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::{SetupRemoval, ShiftForm};
    use crate::domains::attendance::{ShiftRefusal, manage_shifts, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<ShiftForm>) -> laravel::Result<Redirect> {
        save(workspace, None, form).await
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ShiftForm>,
    ) -> laravel::Result<Redirect> {
        save(workspace, Some(id), form).await
    }

    async fn save(workspace: Workspace, id: Option<u64>, form: ShiftForm) -> laravel::Result<Redirect> {
        let saved = match form.details() {
            None => Err(ShiftRefusal::BadHours),
            Some(details) => manage_shifts::save(&ports(), &workspace.tenant, &workspace.user, id, details).await?,
        };
        if let Err(refusal) = saved {
            super::refuse_shift(refusal)?;
        }
        inertia::flash("toast", "Shift disimpan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SetupRemoval>,
    ) -> laravel::Result<Redirect> {
        let archived = manage_shifts::archive(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = archived {
            super::refuse_shift(refusal)?;
        }
        inertia::flash("toast", "Shift diarsipkan.")?;

        Ok(Redirect::to("/attendance/setup").status(303))
    }
}

/// Who may arrange which days, for the roster's handlers.
async fn roster_viewer(
    ports: &impl crate::domains::attendance::Ports,
    workspace: &crate::shared::tenancy::workspace::Workspace,
) -> laravel::Result<crate::domains::attendance::manage_roster::Viewer> {
    let all = workspace
        .can(crate::shared::auth::access::permission::ATTENDANCE_MANAGE)
        .await?;

    crate::domains::attendance::manage_roster::viewer(ports, workspace.scope(), &workspace.user, all).await
}

pub mod rosters {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::time::ToSpan;
    use laravel::time::civil::Date;

    use crate::domains::attendance::delivery::http::requests::{RosterForm, WeekQuery};
    use crate::domains::attendance::delivery::http::responses::{EntryView, PersonChoice, ShiftView};
    use crate::domains::attendance::{Ports, RosterRefusal, manage_roster, ports};
    use crate::domains::organization::{People as _, Ports as _};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(query): Query<WeekQuery>) -> laravel::Result<Page> {
        let all = workspace.can(permission::ATTENDANCE_MANAGE).await?;
        if !all {
            workspace.authorize(permission::SELF_VIEW).await?;
        }
        let ports = ports();
        let today = crate::shared::tenancy::today();
        let chosen = query.week.and_then(|week| week.parse::<Date>().ok()).unwrap_or(today);
        let week = manage_roster::monday_of(chosen)?;
        let viewer = super::roster_viewer(&ports, &workspace).await?;
        let people = ports.organization().people().all(workspace.scope()).await?;
        let theirs: Vec<_> = viewer.overseen(&people).into_iter().cloned().collect();
        let last = week.checked_add(6.days())?;
        let (shifts, rostered) = manage_roster::scheduled(&ports, workspace.scope(), week, last).await?;
        let entries: Vec<EntryView> = rostered
            .iter()
            .filter(|entry| viewer.oversees(entry.employee_id))
            .map(|entry| EntryView::of(entry, &shifts))
            .collect();
        let days = (0..7)
            .map(|offset| Ok(week.checked_add(offset.days())?.to_string()))
            .collect::<laravel::Result<Vec<_>>>()?;

        Ok(inertia::render(
            "rosters/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                week => week.to_string(),
                days => days,
                people => PersonChoice::here(&theirs),
                entries => entries,
                shifts => shifts
                    .into_iter()
                    .filter(|shift| !shift.archived)
                    .map(ShiftView::from)
                    .collect::<Vec<_>>(),
                can => serde_json::json!({ "all": all }),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<RosterForm>) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::roster_viewer(&ports, &workspace).await?;
        let filled = match form.asked() {
            None => Err(RosterRefusal::UnknownShift),
            Some(asked) => manage_roster::fill(&ports, &workspace.tenant, &workspace.user, &viewer, asked).await?,
        };
        if let Err(refusal) = filled {
            super::refuse_roster(refusal)?;
        }
        inertia::flash("toast", "Jadwal disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod roster_entries {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::RosterRemoval;
    use crate::domains::attendance::{manage_roster, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<RosterRemoval>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::roster_viewer(&ports, &workspace).await?;
        let removed = manage_roster::remove(&ports, &workspace.tenant, &workspace.user, &viewer, id).await?;
        if let Err(refusal) = removed {
            super::refuse_roster(refusal)?;
        }
        inertia::flash("toast", "Jadwal dihapus.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod roster_copies {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::RosterCopyForm;
    use crate::domains::attendance::{manage_roster, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<RosterCopyForm>) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::roster_viewer(&ports, &workspace).await?;
        let copied = manage_roster::copy_week(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &viewer,
            form.week,
            &form.employee_ids,
        )
        .await?;
        if let Err(refusal) = copied {
            super::refuse_roster(refusal)?;
        }
        inertia::flash("toast", "Jadwal minggu lalu disalin.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod attendance {
    use laravel::inertia::{self, Page, props};

    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let day = super::my_day(&workspace).await?;

        Ok(inertia::render(
            "attendance/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                linked => day.linked,
                places => day.places,
                date => day.date,
                next => day.next,
                today => day.today,
                history => day.history,
                upcoming => day.upcoming,
                shifts => day.shifts,
                corrections => day.corrections,
            },
        ))
    }
}

pub mod clock_ins {
    use laravel::prelude::*;
    use laravel::validation::ValidRequest;

    use crate::domains::attendance::Direction;
    use crate::domains::attendance::delivery::http::requests::PunchForm;
    use crate::shared::auth::client;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, sent: ValidRequest<PunchForm>) -> laravel::Result<Redirect> {
        let (form, request) = sent.into_parts();
        let command = form.command(Direction::In, client::ip_of(&request)).await?;

        super::punch(workspace, command, "Absen masuk tercatat.").await
    }
}

pub mod clock_outs {
    use laravel::prelude::*;
    use laravel::validation::ValidRequest;

    use crate::domains::attendance::Direction;
    use crate::domains::attendance::delivery::http::requests::PunchForm;
    use crate::shared::auth::client;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, sent: ValidRequest<PunchForm>) -> laravel::Result<Redirect> {
        let (form, request) = sent.into_parts();
        let command = form.command(Direction::Out, client::ip_of(&request)).await?;

        super::punch(workspace, command, "Absen pulang tercatat.").await
    }
}

async fn punch(
    workspace: crate::shared::tenancy::workspace::Workspace,
    command: crate::domains::attendance::ClockCommand,
    done: &str,
) -> laravel::Result<laravel::prelude::Redirect> {
    let ports = crate::domains::attendance::ports();
    let taken =
        crate::domains::attendance::record_punch::clock(&ports, &workspace.tenant, &workspace.user, command).await?;
    if let Err(refusal) = taken {
        refuse_punch(refusal)?;
    }
    laravel::inertia::flash("toast", done)?;

    Ok(laravel::prelude::Redirect::to("/attendance").status(303))
}

/// Who is looking at requests, and whether they decide for everyone.
async fn reviewer(
    ports: &impl crate::domains::attendance::Ports,
    workspace: &crate::shared::tenancy::workspace::Workspace,
) -> laravel::Result<crate::domains::attendance::Reviewer> {
    let approve = workspace
        .can(crate::shared::auth::access::permission::ATTENDANCE_APPROVE)
        .await?;
    if !approve {
        workspace
            .authorize(crate::shared::auth::access::permission::SELF_VIEW)
            .await?;
    }

    crate::domains::attendance::review_requests::reviewer(ports, workspace.scope(), &workspace.user, approve).await
}

pub mod api_clock_ins {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use laravel::validation::ValidRequest;

    use crate::domains::attendance::Direction;
    use crate::domains::attendance::delivery::http::requests::ApiPunchForm;
    use crate::shared::auth::client;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        sent: ValidRequest<ApiPunchForm>,
    ) -> laravel::Result<Response> {
        let (form, request) = sent.into_parts();
        let ip = client::ip_of(&request);

        super::api_punch(workspace, &headers, form, Direction::In, ip).await
    }
}

pub mod api_clock_outs {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use laravel::validation::ValidRequest;

    use crate::domains::attendance::Direction;
    use crate::domains::attendance::delivery::http::requests::ApiPunchForm;
    use crate::shared::auth::client;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        sent: ValidRequest<ApiPunchForm>,
    ) -> laravel::Result<Response> {
        let (form, request) = sent.into_parts();
        let ip = client::ip_of(&request);

        super::api_punch(workspace, &headers, form, Direction::Out, ip).await
    }
}

pub mod api_corrections {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::{ApiCorrectionForm, CorrectionForm};
    use crate::domains::attendance::delivery::http::responses::ApiCorrectionView;
    use crate::domains::attendance::{ports, review_requests};
    use crate::shared::events::correlation_id;
    use crate::shared::events::idempotency::{self, Answer};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<ApiCorrectionForm>,
    ) -> laravel::Result<Response> {
        let Some(key) = idempotency::key_of(&headers) else {
            return Ok(idempotency::no_key());
        };
        let command = CorrectionForm::from(form).command().await?;
        let fingerprint = idempotency::fingerprint("POST /attendance/corrections", format!("{command:?}").as_bytes());

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let command = match command {
                Ok(command) => command,
                Err(field) => return Ok(super::api_refusal(field, "Isi jam sebagai JJ:MM.")),
            };
            let asked = review_requests::request(&ports(), &workspace.tenant, &workspace.user, command).await?;

            Ok(match asked {
                Ok(correction) => Answer {
                    status: 201,
                    body: json!({
                        "data": ApiCorrectionView::from(correction),
                        "correlation_id": correlation_id(),
                    }),
                },
                Err(refusal) => {
                    let (field, message) = super::correction_problem(refusal);
                    super::api_refusal(field, message)
                }
            })
        })
        .await
    }
}

pub mod corrections {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::attendance::delivery::http::requests::{CorrectionForm, CorrectionRemoval, DecisionForm};
    use crate::domains::attendance::{ports, review_requests};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<CorrectionForm>) -> laravel::Result<Redirect> {
        let command = match form.command().await? {
            Ok(command) => command,
            Err("clock_in") => invalid!(clock_in => "Isi jam sebagai JJ:MM."),
            Err(_) => invalid!(clock_out => "Isi jam sebagai JJ:MM."),
        };
        let asked = review_requests::request(&ports(), &workspace.tenant, &workspace.user, command).await?;
        if let Err(refusal) = asked {
            super::refuse_correction(refusal)?;
        }
        inertia::flash("toast", "Koreksi diajukan.")?;

        Ok(Redirect::to("/attendance").status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Redirect> {
        super::decide_correction(&workspace, id, &form).await?;
        inertia::flash(
            "toast",
            if form.approved {
                "Koreksi disetujui."
            } else {
                "Koreksi ditolak."
            },
        )?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<CorrectionRemoval>,
    ) -> laravel::Result<Redirect> {
        super::withdraw_correction(&workspace, id).await?;
        inertia::flash("toast", "Koreksi ditarik.")?;

        Ok(Redirect::to("/attendance").status(303))
    }
}

pub mod punch_reviews {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::DecisionForm;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Redirect> {
        super::review_punch(&workspace, id, &form).await?;
        inertia::flash(
            "toast",
            if form.approved {
                "Absen diterima."
            } else {
                "Absen ditolak."
            },
        )?;

        Ok(Redirect::back().status(303))
    }
}

pub mod approvals {
    use laravel::inertia::{self, Page, props};

    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let waiting = super::waiting_requests(&workspace).await?;

        Ok(inertia::render(
            "attendance-approvals/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                corrections => waiting.corrections,
                swaps => waiting.shift_swaps,
                punches => waiting.punches,
            },
        ))
    }
}

pub mod punch_selfies {
    use laravel::http::header;
    use laravel::prelude::*;

    use crate::domains::attendance::{ports, review_requests};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let ports = ports();
        let reviewer = super::reviewer(&ports, &workspace).await?;
        let picture = review_requests::selfie(&ports, &workspace.tenant, &workspace.user, &reviewer, id)
            .await?
            .or_abort(404)?;
        // PNG or JPEG: the upload rule let nothing else in.
        let kind = if picture.starts_with(b"\x89PNG") {
            "image/png"
        } else {
            "image/jpeg"
        };
        let headers = [(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "no-store")];

        Ok((headers, picture).into_response())
    }
}

pub mod correction_evidence {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::attendance::{ports, review_requests};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let ports = ports();
        let reviewer = super::reviewer(&ports, &workspace).await?;
        let (name, contents) = review_requests::evidence(&ports, &workspace.tenant, &workspace.user, &reviewer, id)
            .await?
            .or_abort(404)?;
        let mut response = Download::new(name, contents).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod reports {
    use std::collections::BTreeSet;

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::time::civil::Date;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::ReportQuery;
    use crate::domains::attendance::delivery::http::responses::{
        BranchView, CoverageView, FlaggedPunchView, RecapView, ReportRow,
    };
    use crate::domains::attendance::report_attendance::{self, Filter};
    use crate::domains::attendance::{SessionStatus, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(query): Query<ReportQuery>) -> laravel::Result<Page> {
        let ports = ports();
        let scope = workspace.scope();
        let viewer = super::report_viewer(&ports, &workspace).await?;
        let now = laravel::now().timestamp();
        let today = crate::shared::tenancy::date_of(now);
        let date = query.date.and_then(|one| one.parse::<Date>().ok()).unwrap_or(today);
        let month = query
            .month
            .filter(|month| report_attendance::month_bounds(month, today).is_some())
            .unwrap_or_else(|| date.strftime("%Y-%m").to_string());
        let filter = Filter {
            site_id: query.site,
            department: query.department.filter(|name| !name.is_empty()),
        };

        let day = report_attendance::book(&ports, scope, &viewer, date, date).await?;
        let mut rows = Vec::new();
        for line in day.lines.iter().filter(|line| filter.keeps(line)) {
            rows.push(ReportRow::of(line, &day.shifts, now, today)?);
        }
        let summary = json!({
            "came": rows.iter().filter(|row| row.session.clock_in.is_some()).count(),
            "not_in": rows
                .iter()
                .filter(|row| row.overdue || row.session.status == SessionStatus::Absent)
                .count(),
            "waiting": rows
                .iter()
                .filter(|row| row.session.status == SessionStatus::InReview)
                .count(),
        });

        let (from, to) = report_attendance::month_bounds(&month, today).or_abort(400)?;
        let period = report_attendance::book(&ports, scope, &viewer, from, to).await?;
        let recap: Vec<RecapView> = report_attendance::recap(period.lines.iter().filter(|line| filter.keeps(line)))
            .into_iter()
            .map(RecapView::from)
            .collect();
        let coverage: Vec<CoverageView> = report_attendance::coverage(&period, &filter, from, to)?
            .into_iter()
            .map(CoverageView::from)
            .collect();
        let branches: Vec<BranchView> =
            report_attendance::branches(period.lines.iter().filter(|line| filter.keeps(line)))
                .into_iter()
                .map(BranchView::from)
                .collect();
        let anomalies: Vec<FlaggedPunchView> = period
            .anomalies
            .into_iter()
            .map(|(person, punch)| {
                let site = period.sites.iter().find(|site| site.id == punch.site_id);

                FlaggedPunchView::of(punch, person.name, site)
            })
            .collect();

        let open =
            report_attendance::book(&ports, scope, &viewer, report_attendance::open_since(today)?, today).await?;
        let mut exceptions = Vec::new();
        for line in open
            .lines
            .iter()
            .filter(|line| line.session.is_exception() && filter.keeps(line))
        {
            exceptions.push(ReportRow::of(line, &open.shifts, now, today)?);
        }

        let departments: BTreeSet<&str> = day
            .people
            .iter()
            .filter(|person| viewer.oversees(person.id))
            .filter_map(|person| person.department.as_deref())
            .collect();
        let sites: Vec<_> = day
            .sites
            .iter()
            .filter(|site| !site.archived)
            .map(|site| json!({ "id": site.id, "name": site.details.name }))
            .collect();

        Ok(inertia::render(
            "attendance-reports/Index",
            props! {
                date => date.to_string(),
                month => month,
                site => filter.site_id,
                department => filter.department,
                sites => sites,
                departments => departments,
                summary => summary,
                rows => rows,
                recap => recap,
                coverage => coverage,
                branches => branches,
                exceptions => exceptions,
                anomalies => anomalies,
                can => json!({ "see": viewer.all || !viewer.team.is_empty() }),
            },
        ))
    }
}

/// Whose attendance a report may show: everyone's by permission, else one's own reports.
async fn report_viewer(
    ports: &impl crate::domains::attendance::Ports,
    workspace: &crate::shared::tenancy::workspace::Workspace,
) -> laravel::Result<crate::domains::attendance::manage_roster::Viewer> {
    let all = workspace
        .can(crate::shared::auth::access::permission::ATTENDANCE_VIEW)
        .await?;
    if !all {
        workspace
            .authorize(crate::shared::auth::access::permission::SELF_VIEW)
            .await?;
    }

    crate::domains::attendance::manage_roster::viewer(ports, workspace.scope(), &workspace.user, all).await
}

pub mod report_recaps {
    use laravel::http::Download;
    use laravel::prelude::*;

    use crate::domains::attendance::delivery::http::requests::ReportQuery;
    use crate::domains::attendance::ports;
    use crate::domains::attendance::report_attendance::{self, Filter};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Query(query): Query<ReportQuery>) -> laravel::Result<Response> {
        let ports = ports();
        let viewer = super::report_viewer(&ports, &workspace).await?;
        laravel::abort_unless(viewer.all || !viewer.team.is_empty(), 403)?;
        let today = crate::shared::tenancy::today();
        let month = query.month.unwrap_or_else(|| today.strftime("%Y-%m").to_string());
        let bounds = report_attendance::month_bounds(&month, today).or_abort(400)?;
        let filter = Filter {
            site_id: query.site,
            department: query.department.filter(|name| !name.is_empty()),
        };
        let bytes =
            report_attendance::export_recap(&ports, &workspace.tenant, &workspace.user, &viewer, &filter, bounds)
                .await?;

        Ok(Download::new(format!("rekap-absensi-{month}.xlsx"), bytes)
            .content_type("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
            .into_response())
    }
}

pub mod api_attendance {
    use laravel::prelude::*;

    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        Ok(api_data(super::my_day(&workspace).await?))
    }
}

pub mod api_attendance_approvals {
    use laravel::prelude::*;

    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        Ok(api_data(super::waiting_requests(&workspace).await?))
    }
}

pub mod api_correction_withdrawals {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::shared::auth::access::permission;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn destroy(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
    ) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let asked = format!("DELETE /attendance/corrections/{id}");

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::withdraw_correction(&workspace, id).await?;

                Ok(done(200, json!({ "id": id })))
            },
        )
        .await
    }
}

pub mod api_correction_decisions {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::DecisionForm;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Response> {
        let asked = format!(
            "PUT /attendance/corrections/{id}/decision {} {:?}",
            form.approved, form.note
        );

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::decide_correction(&workspace, id, &form).await?;

                Ok(done(200, json!({ "id": id, "approved": form.approved })))
            },
        )
        .await
    }
}

pub mod api_punch_reviews {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::DecisionForm;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Response> {
        let asked = format!("PUT /attendance/punches/{id}/review {} {:?}", form.approved, form.note);

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::review_punch(&workspace, id, &form).await?;

                Ok(done(200, json!({ "id": id, "approved": form.approved })))
            },
        )
        .await
    }
}

pub mod api_swaps {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::SwapForm;
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        Ok(api_data(super::swap_board(&workspace).await?))
    }

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<SwapForm>,
    ) -> laravel::Result<Response> {
        let asked = format!(
            "POST /attendance/shift-swaps {} {} {:?}",
            form.entry_id, form.colleague_entry_id, form.reason
        );

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::ask_swap(&workspace, &form).await?;

                Ok(done(
                    201,
                    json!({ "entry_id": form.entry_id, "colleague_entry_id": form.colleague_entry_id }),
                ))
            },
        )
        .await
    }

    pub async fn destroy(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
    ) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let asked = format!("DELETE /attendance/shift-swaps/{id}");

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::cancel_swap(&workspace, id).await?;

                Ok(done(200, json!({ "id": id })))
            },
        )
        .await
    }
}

pub mod api_swap_answers {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::SwapAnswer;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
        Valid(form): Valid<SwapAnswer>,
    ) -> laravel::Result<Response> {
        let asked = format!("PUT /attendance/shift-swaps/{id}/answer {}", form.agree);

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::answer_swap(&workspace, id, form.agree).await?;

                Ok(done(200, json!({ "id": id, "agree": form.agree })))
            },
        )
        .await
    }
}

pub mod api_swap_decisions {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::attendance::delivery::http::requests::DecisionForm;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Response> {
        let asked = format!(
            "PUT /attendance/shift-swaps/{id}/decision {} {:?}",
            form.approved, form.note
        );

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::decide_swap(&workspace, id, &form).await?;

                Ok(done(200, json!({ "id": id, "approved": form.approved })))
            },
        )
        .await
    }
}
