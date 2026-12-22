//! Performance: what HR keeps, and what people and their managers do with goals.

use laravel::validation::invalid;

use crate::domains::organization::{Person, manage_delegations};
use crate::domains::performance::delivery::http::responses;
use crate::domains::performance::delivery::http::responses::People;
use crate::domains::performance::{
    Audience, CalibrationRefusal, CheckinRefusal, CompetencyRefusal, Cycle, CycleRefusal, CycleStatus, FeedbackRefusal,
    GoalRefusal, MeetingRefusal, Ports, ProposalRefusal, ResultRefusal, ReviewRefusal, Viewer, policies,
    report_performance,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

/// Who is looking: their employee record, and whether they keep performance.
async fn viewer(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Viewer> {
    let me = manage_delegations::person_of(ports.organization(), workspace.scope(), workspace.user.id).await?;

    Ok(Viewer {
        employee_id: me.map(|person| person.id),
        manages: workspace.can(permission::PERFORMANCE_MANAGE).await?,
    })
}

/// The names in use on the records of people who work here, once each.
fn names_in_use(people: &People, of: impl Fn(&Person) -> Option<&str>) -> Vec<String> {
    let mut names: Vec<String> = people
        .values()
        .filter(|person| person.here())
        .filter_map(of)
        .map(str::to_owned)
        .collect();
    names.sort_unstable();
    names.dedup();

    names
}

/// The refusal as a message under the field that can put it right.
fn refuse_cycle(refusal: CycleRefusal) -> laravel::Result<()> {
    use CycleRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::BadName => invalid!(name => "Isi nama siklus, paling banyak 120 karakter."),
        Refusal::NameTaken => invalid!(name => "Sudah ada siklus dengan nama itu."),
        Refusal::BadPeriod => invalid!(ends_on => "Tanggal selesai harus sesudah tanggal mulai."),
        Refusal::BadJoinDate => invalid!(join_until => "Batas tanggal masuk tidak boleh sesudah siklus selesai."),
        Refusal::BadScope => invalid!(scope_names => "Pilih sekurangnya satu departemen atau cabang."),
        Refusal::BadWeights => invalid!(kpi_weight => "Bobot KPI dan kompetensi harus berjumlah 100."),
        Refusal::BadRelationWeights => {
            invalid!(manager_weight => "Bobot atasan, diri sendiri, rekan, dan bawahan harus berjumlah 100.")
        }
        Refusal::BadThreshold => invalid!(anonymity_threshold => "Ambang anonimitas antara 3 dan 20."),
        Refusal::BadCap => invalid!(achievement_cap => "Batas capaian antara 100 dan 200 persen."),
        Refusal::BadScale => {
            invalid!(scale_labels => "Isi kelima label skala, masing-masing paling banyak 40 karakter.")
        }
        Refusal::BadStatus => invalid!(status => "Tahap siklus ini sudah berubah. Muat ulang halaman."),
        Refusal::Frozen => {
            invalid!(status => "Sesudah siklus dibuka, hanya nama, tanggal selesai, dan frekuensi check-in yang bisa diubah, dan siklus tidak bisa dihapus.")
        }
        Refusal::NoParticipants => {
            invalid!(status => "Belum ada peserta yang memenuhi syarat. Periksa cakupan dan batas tanggal masuk.")
        }
        Refusal::NotEligible => {
            invalid!(employee_ids => "Ada karyawan yang tidak bisa ikut: sudah keluar, belum mulai, atau masuk sesudah batas tanggal masuk.")
        }
        Refusal::AlreadyParticipant => invalid!(employee_ids => "Karyawan itu sudah menjadi peserta."),
        Refusal::HasGoals => {
            invalid!(employee_ids => "Peserta yang sudah punya target tidak bisa dikeluarkan.")
        }
        Refusal::MissingCompetencies => {
            invalid!(status => "Ada peserta yang belum punya kompetensi untuk dinilai. Tambahkan kompetensi yang berlaku bagi mereka, lalu buka penilaian.")
        }
    }
}

fn refuse_proposal(refusal: ProposalRefusal) -> laravel::Result<()> {
    use ProposalRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::Closed => invalid!(peer_ids => "Daftar rekan penilai sudah ditutup."),
        Refusal::NotUsed => invalid!(peer_ids => "Siklus ini tidak memakai penilaian rekan."),
        Refusal::NotEligible => {
            invalid!(peer_ids => "Ada orang yang tidak bisa menjadi rekan penilai: diri sendiri, atasan, bawahan, atau yang tidak aktif atau belum punya akun.")
        }
        Refusal::TooMany => {
            invalid!(peer_ids => format!("Paling banyak {} rekan penilai.", policies::MAX_PEERS))
        }
        Refusal::OwnRequest => invalid!(peer_ids => "Anda tidak bisa memutuskan usulan Anda sendiri."),
    }
}

/// Under fields that are never kept in the session.
fn refuse_review(refusal: ReviewRefusal) -> laravel::Result<()> {
    use ReviewRefusal as Refusal;

    match refusal {
        Refusal::Unknown | Refusal::NotYet => laravel::abort_unless(false, 404),
        Refusal::Closed => invalid!(answers => "Penilaian sudah ditutup."),
        Refusal::Submitted => invalid!(answers => "Penilaian ini sudah dikirim dan tidak bisa diubah."),
        Refusal::BadCompetency => invalid!(answers => "Formulir ini sudah berubah. Muat ulang halaman."),
        Refusal::BadScore => invalid!(answers => "Nilai harus 1 sampai 5."),
        Refusal::LongComment => invalid!(answers => "Komentar dan catatan paling banyak 1000 karakter."),
        Refusal::Incomplete => {
            invalid!(answers => "Beri nilai pada setiap kompetensi sebelum mengirim. Tanpa kompetensi, isi catatan.")
        }
    }
}

/// Under fields that are never kept in the session.
fn refuse_meeting(refusal: MeetingRefusal) -> laravel::Result<()> {
    use MeetingRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::NotYourPair => {
            invalid!(with_employee_id => "Pertemuan 1-on-1 hanya dengan atasan Anda atau bawahan langsung yang sudah punya akun.")
        }
        Refusal::BadTime => invalid!(scheduled_time => "Jam ditulis seperti 09:30."),
        Refusal::LongAgenda => invalid!(agenda => "Agenda paling banyak 2000 karakter."),
        Refusal::LongNotes => invalid!(shared_notes => "Catatan paling banyak 5000 karakter."),
        Refusal::Stale => {
            invalid!(shared_notes => "Catatan sudah diubah oleh orang lain sejak halaman ini dibuka. Salin tulisan Anda, lalu muat ulang.")
        }
        Refusal::Cancelled => invalid!(agenda => "Pertemuan yang dibatalkan tidak bisa diisi."),
        Refusal::Unpaired => {
            invalid!(agenda => "Garis atasan sudah berubah, sehingga pertemuan ini tinggal dibaca.")
        }
        Refusal::BadTitle => invalid!(action_text => "Tulis apa yang perlu dikerjakan, paling banyak 200 karakter."),
        Refusal::BadOwner => invalid!(owner_employee_id => "Pemiliknya salah satu dari kalian berdua."),
    }
}

fn refuse_feedback(refusal: FeedbackRefusal) -> laravel::Result<()> {
    use FeedbackRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::Yourself => invalid!(recipient_id => "Pilih orang lain."),
        Refusal::NotEligible => {
            invalid!(recipient_id => "Orang itu tidak aktif atau belum punya akun untuk membacanya.")
        }
        Refusal::Empty => invalid!(feedback_text => "Tulis isinya."),
        Refusal::Long => invalid!(feedback_text => "Paling banyak 2000 karakter."),
    }
}

/// Under fields that are never kept in the session.
fn refuse_calibration(refusal: CalibrationRefusal) -> laravel::Result<()> {
    use CalibrationRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::Closed => invalid!(calibration_reason => "Kalibrasi siklus ini sudah ditutup."),
        Refusal::NoReason => invalid!(calibration_reason => "Tulis alasan perubahannya."),
        Refusal::LongReason => invalid!(calibration_reason => "Alasan paling banyak 1000 karakter."),
        Refusal::BadScore => invalid!(score => "Skor antara 1 dan 5."),
        Refusal::Stale => {
            invalid!(calibration_reason => "Anggota komite lain sudah mengubahnya. Muat ulang, lalu periksa lagi.")
        }
        Refusal::BadMember => {
            invalid!(employee_id => "Anggota komite harus karyawan aktif yang sudah punya akun.")
        }
        Refusal::BadDepartments => invalid!(departments => "Pilih sekurangnya satu departemen, atau semua."),
        Refusal::Frozen => invalid!(employee_id => "Komite tidak bisa diubah sesudah hasil terbit."),
        Refusal::PotentialClosed => {
            invalid!(potential => "Potensi hanya bisa diisi selama penilaian dibuka.")
        }
    }
}

fn refuse_result(refusal: ResultRefusal) -> laravel::Result<()> {
    use ResultRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::Acknowledged => invalid!(response_text => "Hasil ini sudah Anda akui."),
        Refusal::LongResponse => invalid!(response_text => "Tanggapan paling banyak 1000 karakter."),
    }
}

fn refuse_competency(refusal: CompetencyRefusal) -> laravel::Result<()> {
    use CompetencyRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::BadName => invalid!(name => "Isi nama kompetensi, paling banyak 120 karakter."),
        Refusal::NameTaken => invalid!(name => "Sudah ada kompetensi dengan nama itu."),
        Refusal::BadDescription => invalid!(description => "Deskripsi paling banyak 1000 karakter."),
        Refusal::BadLevels => {
            invalid!(levels => "Isi penjelasan untuk kelima tingkat, masing-masing paling banyak 500 karakter.")
        }
        Refusal::BadTarget => {
            invalid!(items => "Sebutkan departemen atau jabatannya, dan jangan memilih kompetensi yang sama dua kali untuk sasaran yang sama.")
        }
        Refusal::Frozen => invalid!(items => "Kompetensi siklus ini sudah tidak bisa diubah."),
    }
}

fn refuse_goal(refusal: GoalRefusal) -> laravel::Result<()> {
    use GoalRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::NotTheirs => laravel::abort_unless(false, 403),
        Refusal::Closed => invalid!(plan => "Siklus ini tidak sedang menerima perubahan target."),
        Refusal::BadTitle => invalid!(title => "Isi judul target dan setiap hasil kunci, paling banyak 150 karakter."),
        Refusal::BadDescription => invalid!(description => "Deskripsi paling banyak 1000 karakter."),
        Refusal::BadWeight => invalid!(weight => "Bobot antara 1 dan 100."),
        Refusal::BadMeasures => invalid!(measures => "KPI punya satu ukuran; OKR punya 1 sampai 10 hasil kunci."),
        Refusal::BadTarget => invalid!(measures => "Target harus lebih dari nol."),
        Refusal::BadUnit => invalid!(measures => "Satuan paling banyak 30 karakter."),
        Refusal::BadParent => invalid!(parent_id => "Target induk itu tidak bisa dipakai. Pilih yang lain."),
        Refusal::BadDepartment => invalid!(department => "Pilih departemennya."),
        Refusal::WeightNot100(total) => {
            invalid!(plan => format!("Jumlah bobot harus tepat 100. Sekarang {total}."))
        }
        Refusal::Empty => invalid!(plan => "Belum ada target untuk dikirim."),
        Refusal::NotWaiting => invalid!(decision => "Tidak ada yang menunggu persetujuan. Muat ulang halaman."),
        Refusal::OwnPlan => invalid!(decision => "Anda tidak bisa menyetujui target Anda sendiri."),
        Refusal::NeedsNote => invalid!(note => "Tulis apa yang perlu diperbaiki."),
        Refusal::LongNote => invalid!(note => "Catatan paling banyak 500 karakter."),
        Refusal::HasCheckins => invalid!(plan => "Target yang sudah punya check-in tidak bisa dihapus."),
        Refusal::NotParticipant => invalid!(title => "Karyawan ini bukan peserta siklus."),
    }
}

fn refuse_checkin(refusal: CheckinRefusal) -> laravel::Result<()> {
    use CheckinRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::NotTheirs => laravel::abort_unless(false, 403),
        Refusal::NotRunning => invalid!(note => "Check-in dibuka saat siklus sedang berjalan."),
        Refusal::NotApproved => invalid!(note => "Target harus disetujui atasan sebelum bisa diisi check-in."),
        Refusal::Empty => invalid!(note => "Isi sekurangnya satu nilai atau sebuah catatan."),
        Refusal::BadValue => {
            invalid!(values => "Ada nilai yang tidak cocok dengan ukurannya. Ukuran ya/tidak diisi 0 atau 1.")
        }
        Refusal::BadFile => invalid!(evidence => "Bukti harus PDF, PNG, atau JPEG."),
        Refusal::FileTooLarge => invalid!(evidence => "Ukuran berkas paling besar 5 MB."),
        Refusal::LongNote => invalid!(note => "Catatan paling banyak 1000 karakter."),
    }
}

pub mod cycles {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::{CycleForm, PerformanceAction};
    use crate::domains::performance::delivery::http::responses::{
        CycleView, GoalView, MemberRow, ParentOption, PersonOption, committee_rows,
    };
    use crate::domains::performance::{
        CycleSettings, CycleStatus, ParticipantScope, calibrate_results, manage_competencies, manage_cycles,
        manage_goals, manage_participants, policies, ports,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::PERFORMANCE_MANAGE).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let cycles: Vec<CycleView> = manage_cycles::list(&ports, scope)
            .await?
            .into_iter()
            .map(CycleView::from)
            .collect();
        let people = manage_participants::people(&ports, scope).await?;

        Ok(inertia::render(
            "performance/Cycles",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                cycles => cycles,
                departments => super::names_in_use(&people, |person| person.department.as_deref()),
                branches => super::names_in_use(&people, |person| person.branch.as_deref()),
                defaults => CycleSettings::default(),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<CycleForm>) -> laravel::Result<Redirect> {
        let asked = form.creating()?;
        match manage_cycles::create(&ports(), &workspace.tenant, &workspace.user, asked).await? {
            Ok(cycle) => {
                inertia::flash("toast", "Draf siklus disimpan.")?;
                Ok(Redirect::to(format!("/performance/cycles/{}", cycle.id)).status(303))
            }
            Err(refusal) => {
                super::refuse_cycle(refusal)?;
                Ok(Redirect::back().status(303))
            }
        }
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::PERFORMANCE_MANAGE).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let cycle = manage_cycles::find(&ports, scope, id).await?.or_abort(404)?;
        let members = manage_goals::members(&ports, &workspace.tenant, &cycle).await?;
        let people = manage_participants::people(&ports, scope).await?;
        let mut rows: Vec<MemberRow> = members
            .iter()
            .map(|(participant, goals)| MemberRow::of(&cycle, participant, goals, &people))
            .collect();
        rows.sort_by(|left, right| {
            left.name
                .cmp(&right.name)
                .then(left.employee_id.cmp(&right.employee_id))
        });
        let (shared, checkins) = manage_goals::shared_goals(&ports, scope, id).await?;
        let goals: Vec<GoalView> = shared
            .iter()
            .map(|goal| GoalView::of(&cycle, goal, &shared, &checkins, &people))
            .collect();
        let parents: Vec<ParentOption> = shared.iter().map(ParentOption::from).collect();
        let open_for_people = matches!(
            cycle.status,
            CycleStatus::Draft | CycleStatus::GoalSetting | CycleStatus::InProgress
        );
        let mut eligible: Vec<PersonOption> = people
            .values()
            .filter(|_| open_for_people)
            .filter(|person| !members.iter().any(|(one, _)| one.employee_id == person.id))
            .filter(|person| policies::eligible(person, cycle.details.join_until, &ParticipantScope::All))
            .cloned()
            .map(PersonOption::from)
            .collect();
        eligible.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        let committee = committee_rows(calibrate_results::committee(&ports, scope, id).await?, &people);
        let mut candidates: Vec<PersonOption> = people
            .values()
            .filter(|person| person.here() && person.user_id.is_some())
            .cloned()
            .map(PersonOption::from)
            .collect();
        candidates.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        let chosen = manage_competencies::of_cycle(&ports, scope, id).await?;
        let library: Vec<_> = manage_competencies::library(&ports, scope)
            .await?
            .into_iter()
            .filter(|one| !one.archived)
            .map(|one| serde_json::json!({ "id": one.id, "name": one.details.name }))
            .collect();
        let departments = super::names_in_use(&people, |person| person.department.as_deref());
        let branches = super::names_in_use(&people, |person| person.branch.as_deref());
        let positions = super::names_in_use(&people, |person| person.position.as_deref());

        Ok(inertia::render(
            "performance/Cycle",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                today => tenancy::today().to_string(),
                cycle => CycleView::from(cycle),
                members => rows,
                goals => goals,
                parents => parents,
                eligible => eligible,
                competencies => chosen,
                library => library,
                departments => departments,
                branches => branches,
                positions => positions,
                committee => committee,
                candidates => candidates,
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<CycleForm>,
    ) -> laravel::Result<Redirect> {
        let details = form.details()?;
        match manage_cycles::update(&ports(), &workspace.tenant, &workspace.user, id, details).await? {
            Ok(()) => inertia::flash("toast", "Siklus disimpan.")?,
            Err(refusal) => super::refuse_cycle(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<PerformanceAction>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize(permission::PERFORMANCE_MANAGE).await?;
        match manage_cycles::remove(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => {
                inertia::flash("toast", "Draf siklus dihapus.")?;
                Ok(Redirect::to("/performance/cycles").status(303))
            }
            Err(refusal) => {
                super::refuse_cycle(refusal)?;
                Ok(Redirect::back().status(303))
            }
        }
    }
}

pub mod cycle_advancements {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::AdvancementForm;
    use crate::domains::performance::{manage_cycles, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<AdvancementForm>,
    ) -> laravel::Result<Redirect> {
        let to = form.next()?;
        match manage_cycles::advance(&ports(), &workspace.tenant, &workspace.user, id, to).await? {
            Ok(()) => inertia::flash("toast", "Tahap siklus diperbarui.")?,
            Err(refusal) => super::refuse_cycle(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod cycle_participants {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::performance::delivery::http::requests::{ParticipantsForm, PerformanceAction};
    use crate::domains::performance::{manage_participants, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ParticipantsForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let (tenant, user) = (&workspace.tenant, &workspace.user);
        if form.from_scope == Some(true) {
            match manage_participants::add_from_scope(&ports, tenant, user, id).await? {
                Ok(0) => inertia::flash("toast", "Tidak ada peserta baru.")?,
                Ok(count) => inertia::flash("toast", format!("{count} peserta ditambahkan."))?,
                Err(refusal) => super::refuse_cycle(refusal)?,
            }
        } else {
            let chosen = form.employee_ids.unwrap_or_default();
            if chosen.is_empty() {
                invalid!(employee_ids => "Pilih sekurangnya satu karyawan.");
            }
            match manage_participants::add(&ports, tenant, user, id, chosen).await? {
                Ok(added) => inertia::flash("toast", format!("{added} peserta ditambahkan."))?,
                Err(refusal) => super::refuse_cycle(refusal)?,
            }
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params((id, employee)): Params<(u64, u64)>,
        Valid(_): Valid<PerformanceAction>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize(permission::PERFORMANCE_MANAGE).await?;
        match manage_participants::remove(&ports(), &workspace.tenant, &workspace.user, id, employee).await? {
            Ok(()) => inertia::flash("toast", "Peserta dikeluarkan.")?,
            Err(refusal) => super::refuse_cycle(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod cycle_competencies {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CycleCompetenciesForm;
    use crate::domains::performance::{manage_competencies, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<CycleCompetenciesForm>,
    ) -> laravel::Result<Redirect> {
        let choices = form.choices()?;
        match manage_competencies::set_for_cycle(&ports(), &workspace.tenant, &workspace.user, id, choices).await? {
            Ok(()) => inertia::flash("toast", "Kompetensi siklus disimpan.")?,
            Err(refusal) => super::refuse_competency(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod competencies {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::{CompetencyForm, PerformanceAction};
    use crate::domains::performance::{manage_competencies, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::PERFORMANCE_MANAGE).await?;
        let competencies: Vec<_> = manage_competencies::library(&ports(), workspace.scope())
            .await?
            .into_iter()
            .map(|one| {
                serde_json::json!({
                    "id": one.id,
                    "name": one.details.name,
                    "description": one.details.description,
                    "levels": one.details.levels,
                    "archived": one.archived,
                })
            })
            .collect();

        Ok(inertia::render(
            "performance/Competencies",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                competencies => competencies,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<CompetencyForm>) -> laravel::Result<Redirect> {
        save(&workspace, None, form).await
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<CompetencyForm>,
    ) -> laravel::Result<Redirect> {
        save(&workspace, Some(id), form).await
    }

    async fn save(workspace: &Workspace, id: Option<u64>, form: CompetencyForm) -> laravel::Result<Redirect> {
        let details = form.details();
        match manage_competencies::save(&ports(), &workspace.tenant, &workspace.user, id, details).await? {
            Ok(()) => inertia::flash("toast", "Kompetensi disimpan.")?,
            Err(refusal) => super::refuse_competency(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<PerformanceAction>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize(permission::PERFORMANCE_MANAGE).await?;
        match manage_competencies::archive(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => inertia::flash("toast", "Kompetensi diarsipkan.")?,
            Err(refusal) => super::refuse_competency(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

/// What one person's plan page is given, for them or for whoever answers it.
async fn plan_view(
    ports: &impl Ports,
    workspace: &Workspace,
    viewer: &Viewer,
    cycle_id: u64,
    employee_id: u64,
) -> laravel::Result<Option<(responses::PlanView, Vec<responses::ParentOption>)>> {
    use crate::domains::performance::{CycleStatus, PlanStatus, manage_goals, manage_participants, policies};

    let found = manage_goals::plan(ports, &workspace.tenant, viewer, cycle_id, employee_id).await?;
    let Ok(plan) = found else {
        return Ok(None);
    };
    let people = manage_participants::people(ports, workspace.scope()).await?;
    let (shared, _) = manage_goals::shared_goals(ports, workspace.scope(), cycle_id).await?;
    // A person's goals hang under the company's, or their own department's.
    let parents: Vec<_> = shared
        .iter()
        .filter(|goal| {
            policies::may_parent(
                crate::domains::performance::GoalLevel::Individual,
                plan.participant.department.as_deref(),
                goal.level,
                goal.department.as_deref(),
            )
        })
        .map(responses::ParentOption::from)
        .collect();
    let takes_goals = plan.cycle.status.takes_goals();
    let view = responses::PlanView {
        employee_id,
        name: people.get(&employee_id).map(|one| one.name.clone()).unwrap_or_default(),
        manager: plan
            .participant
            .manager_employee_id
            .and_then(|id| people.get(&id))
            .map(|one| one.name.clone()),
        status: plan.participant.plan.status,
        note: plan.participant.plan.note.clone(),
        total_weight: plan.total_weight(),
        progress: plan.progress().to_string(),
        goals: plan
            .goals
            .iter()
            .map(|goal| responses::GoalView::of(&plan.cycle, goal, &shared, &plan.checkins, &people))
            .collect(),
        can_edit: takes_goals && policies::may_edit(viewer, &plan.participant),
        can_decide: takes_goals
            && plan.participant.plan.status == PlanStatus::Submitted
            && policies::may_decide(viewer, &plan.participant).is_ok(),
        can_check_in: plan.cycle.status == CycleStatus::InProgress
            && plan.participant.plan.version > 0
            && policies::may_edit(viewer, &plan.participant),
        reviews: plan
            .reviews
            .into_iter()
            .map(|review| responses::ReviewView::of(review, &people))
            .collect(),
    };

    Ok(Some((view, parents)))
}

pub mod my_goals {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CycleChoiceQuery;
    use crate::domains::performance::delivery::http::responses::{CycleOption, CycleView, GoalView};
    use crate::domains::performance::{manage_goals, manage_participants, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<CycleChoiceQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let cycles = match viewer.employee_id {
            Some(me) => manage_goals::cycles_of(&ports, scope, me).await?,
            None => Vec::new(),
        };
        let chosen = match asked.cycle {
            Some(id) => Some(cycles.iter().find(|one| one.id == id).or_abort(404)?),
            None => cycles.iter().find(|one| one.status.takes_goals()).or(cycles.first()),
        };
        let options: Vec<CycleOption> = cycles.iter().map(CycleOption::from).collect();
        let (mut plan, mut parents, mut shared_goals) = (None, Vec::new(), Vec::new());
        if let (Some(cycle), Some(me)) = (chosen, viewer.employee_id) {
            // Their own page: what HR may do for others does not apply to their own goals.
            if let Some((view, above)) = super::plan_view(&ports, &workspace, &viewer, cycle.id, me).await? {
                plan = Some(view);
                parents = above;
            }
            let (shared, checkins) = manage_goals::shared_goals(&ports, scope, cycle.id).await?;
            let people = manage_participants::people(&ports, scope).await?;
            shared_goals = shared
                .iter()
                .map(|goal| GoalView::of(cycle, goal, &shared, &checkins, &people))
                .collect();
        }

        Ok(inertia::render(
            "performance/MyGoals",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                has_record => viewer.employee_id.is_some(),
                cycles => options,
                cycle => chosen.cloned().map(CycleView::from),
                plan => plan,
                parents => parents,
                shared => shared_goals,
            },
        ))
    }
}

pub mod team_goals {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CycleChoiceQuery;
    use crate::domains::performance::delivery::http::responses::{CycleOption, CycleView, MemberRow, PotentialRow};
    use crate::domains::performance::{CycleStatus, manage_cycles, manage_goals, manage_participants, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<CycleChoiceQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let mut cycles = match viewer.employee_id {
            Some(me) => manage_goals::cycles_managed_by(&ports, scope, me).await?,
            None => Vec::new(),
        };
        // Whoever keeps performance may open anyone's plan, in a cycle where nobody answers to them.
        if let Some(id) = asked.cycle
            && viewer.manages
            && !cycles.iter().any(|one| one.id == id)
            && let Some(other) = manage_cycles::find(&ports, scope, id)
                .await?
                .filter(|cycle| cycle.status != CycleStatus::Draft)
        {
            cycles.push(other);
        }
        let chosen = match asked.cycle {
            Some(id) => Some(cycles.iter().find(|one| one.id == id).or_abort(404)?),
            None => cycles.iter().find(|one| one.status.takes_goals()).or(cycles.first()),
        };
        let options: Vec<CycleOption> = cycles.iter().map(CycleOption::from).collect();
        let mut team: Vec<MemberRow> = Vec::new();
        let (mut plan, mut parents) = (None, Vec::new());
        let mut potentials: Vec<PotentialRow> = Vec::new();
        if let Some(cycle) = chosen {
            let people = manage_participants::people(&ports, scope).await?;
            let members = manage_goals::members(&ports, &workspace.tenant, cycle).await?;
            if cycle.status == CycleStatus::Review {
                let mine = Some(workspace.user.sub.as_str());
                potentials = members
                    .iter()
                    .map(|(one, _)| one)
                    .filter(|one| viewer.employee_id.is_some() && one.manager_employee_id == viewer.employee_id)
                    .map(|one| {
                        let own = one.potential_by_sub.as_deref() == mine;

                        PotentialRow {
                            employee_id: one.employee_id,
                            name: people
                                .get(&one.employee_id)
                                .map(|person| person.name.clone())
                                .unwrap_or_default(),
                            potential: one.potential.filter(|_| own),
                            given_by_another: one.potential.is_some() && !own,
                        }
                    })
                    .collect();
                potentials.sort_by(|left, right| {
                    left.name
                        .cmp(&right.name)
                        .then(left.employee_id.cmp(&right.employee_id))
                });
            }
            team = members
                .iter()
                .filter(|(one, _)| viewer.employee_id.is_some() && one.manager_employee_id == viewer.employee_id)
                .map(|(one, goals)| MemberRow::of(cycle, one, goals, &people))
                .collect();
            team.sort_by(|left, right| {
                left.name
                    .cmp(&right.name)
                    .then(left.employee_id.cmp(&right.employee_id))
            });
            if let Some(employee) = asked.employee {
                let found = super::plan_view(&ports, &workspace, &viewer, cycle.id, employee)
                    .await?
                    .or_abort(404)?;
                plan = Some(found.0);
                parents = found.1;
            }
        }

        Ok(inertia::render(
            "performance/TeamGoals",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                has_record => viewer.employee_id.is_some(),
                cycles => options,
                cycle => chosen.cloned().map(CycleView::from),
                team => team,
                plan => plan,
                parents => parents,
                potentials => potentials,
            },
        ))
    }
}

pub mod potentials {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::PotentialForm;
    use crate::domains::performance::{calibrate_results, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params((cycle, employee)): Params<(u64, u64)>,
        Valid(form): Valid<PotentialForm>,
    ) -> laravel::Result<Redirect> {
        let given = form.given()?;
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let (tenant, user) = (&workspace.tenant, &workspace.user);
        match calibrate_results::rate_potential(&ports, tenant, user, me, cycle, employee, given).await? {
            Ok(()) => inertia::flash("toast", "Potensi disimpan.")?,
            Err(refusal) => super::refuse_calibration(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod goals {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::{GoalForm, PerformanceAction};
    use crate::domains::performance::{manage_goals, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<GoalForm>) -> laravel::Result<Redirect> {
        let (cycle_id, asked) = form.drafting()?;
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_goals::create(&ports, &workspace.tenant, &workspace.user, &viewer, cycle_id, asked).await? {
            Ok(_) => inertia::flash("toast", "Target disimpan.")?,
            Err(refusal) => super::refuse_goal(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<GoalForm>,
    ) -> laravel::Result<Redirect> {
        let details = form.details()?;
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_goals::update(&ports, &workspace.tenant, &workspace.user, &viewer, id, details).await? {
            Ok(()) => inertia::flash("toast", "Target diperbarui.")?,
            Err(refusal) => super::refuse_goal(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<PerformanceAction>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_goals::remove(&ports, &workspace.tenant, &workspace.user, &viewer, id).await? {
            Ok(()) => inertia::flash("toast", "Target dihapus.")?,
            Err(refusal) => super::refuse_goal(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod plan_submissions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::SubmissionForm;
    use crate::domains::performance::{manage_goals, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(cycle): Params<u64>,
        Valid(form): Valid<SubmissionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_goals::submit(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &viewer,
            cycle,
            form.employee_id,
        )
        .await?
        {
            Ok(()) => inertia::flash("toast", "Target dikirim ke atasan.")?,
            Err(refusal) => super::refuse_goal(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod plan_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::DecisionForm;
    use crate::domains::performance::{manage_goals, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params((cycle, employee)): Params<(u64, u64)>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_goals::decide(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &viewer,
            cycle,
            employee,
            form.approved,
            form.note,
        )
        .await?
        {
            Ok(()) => inertia::flash(
                "toast",
                if form.approved {
                    "Target disetujui."
                } else {
                    "Target dikembalikan."
                },
            )?,
            Err(refusal) => super::refuse_goal(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod checkins {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CheckinForm;
    use crate::domains::performance::{manage_checkins, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(goal): Params<u64>,
        Valid(form): Valid<CheckinForm>,
    ) -> laravel::Result<Redirect> {
        let recording = form.recording().await?;
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_checkins::record(&ports, &workspace.tenant, &workspace.user, &viewer, goal, recording).await? {
            Ok(_) => inertia::flash("toast", "Check-in disimpan.")?,
            Err(refusal) => super::refuse_checkin(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod checkin_evidence {
    use laravel::http::{Download, IntoResponse, header};
    use laravel::prelude::*;

    use crate::domains::performance::{manage_checkins, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        let found = manage_checkins::evidence(&ports, &workspace.tenant, &workspace.user, &viewer, id).await?;
        let (file, contents) = match found {
            Ok(found) => found,
            Err(refusal) => {
                super::refuse_checkin(refusal)?;
                return Err(laravel::abort_with(404, "Berkas tidak ada."));
            }
        };
        let mut response = Download::new(file.name, contents)
            .content_type(file.mime)
            .into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod peer_proposals {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::{
        CycleChoiceQuery, PeersForm, PerformanceAction, ProposalDecisionForm,
    };
    use crate::domains::performance::delivery::http::responses::{
        CycleOption, CycleView, PersonOption, ProposalView, TeamProposals,
    };
    use crate::domains::performance::{
        Cycle, CycleStatus, manage_cycles, manage_goals, manage_participants, manage_peers, policies, ports,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<CycleChoiceQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let mut cycles: Vec<Cycle> = if viewer.manages {
            manage_cycles::list(&ports, scope)
                .await?
                .into_iter()
                .filter(|cycle| cycle.status != CycleStatus::Draft)
                .collect()
        } else if let Some(me) = viewer.employee_id {
            let mut theirs = manage_goals::cycles_of(&ports, scope, me).await?;
            for other in manage_goals::cycles_managed_by(&ports, scope, me).await? {
                if !theirs.iter().any(|one| one.id == other.id) {
                    theirs.push(other);
                }
            }
            theirs.sort_by_key(|cycle| std::cmp::Reverse(cycle.id));
            theirs
        } else {
            Vec::new()
        };
        cycles.retain(|cycle| cycle.details.settings.relation_weights.peer > 0);
        let chosen = match asked.cycle {
            Some(id) => Some(cycles.iter().find(|one| one.id == id).or_abort(404)?),
            None => cycles
                .iter()
                .find(|one| manage_peers::open_for_peers(one))
                .or(cycles.first()),
        };
        let options: Vec<CycleOption> = cycles.iter().map(CycleOption::from).collect();
        let (mut proposals, mut candidates, mut team) = (Vec::new(), Vec::new(), Vec::new());
        let mut takes_part = false;
        if let Some(cycle) = chosen {
            let people = manage_participants::people(&ports, scope).await?;
            if let Some(me) = viewer.employee_id
                && let Some(mine) = manage_peers::mine(&ports, &workspace.tenant, cycle, me).await?
            {
                takes_part = true;
                proposals = mine
                    .proposals
                    .iter()
                    .map(|one| ProposalView::of(one, &people))
                    .collect();
                candidates = mine.candidates.into_iter().map(PersonOption::from).collect::<Vec<_>>();
            }
            team = manage_peers::team(&ports, &workspace.tenant, cycle, &viewer)
                .await?
                .iter()
                .map(|(participant, theirs)| TeamProposals::of(participant, theirs, &people))
                .collect::<Vec<_>>();
            team.sort_by(|left, right| {
                left.name
                    .cmp(&right.name)
                    .then(left.employee_id.cmp(&right.employee_id))
            });
        }
        let open = chosen.is_some_and(manage_peers::open_for_peers);

        Ok(inertia::render(
            "performance/PeerProposals",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                has_record => viewer.employee_id.is_some(),
                cycles => options,
                cycle => chosen.cloned().map(CycleView::from),
                open => open,
                takes_part => takes_part,
                max_peers => policies::MAX_PEERS,
                proposals => proposals,
                candidates => candidates,
                team => team,
            },
        ))
    }

    pub async fn store(
        workspace: Workspace,
        Params(cycle): Params<u64>,
        Valid(form): Valid<PeersForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_peers::propose(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &viewer,
            cycle,
            form.peer_ids,
        )
        .await?
        {
            Ok(0) => inertia::flash("toast", "Rekan itu sudah diusulkan.")?,
            Ok(_) => inertia::flash("toast", "Usulan dikirim ke atasan.")?,
            Err(refusal) => super::refuse_proposal(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ProposalDecisionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_peers::decide(&ports, &workspace.tenant, &workspace.user, &viewer, id, form.approved).await? {
            Ok(()) => inertia::flash(
                "toast",
                if form.approved {
                    "Rekan disetujui."
                } else {
                    "Usulan ditolak."
                },
            )?,
            Err(refusal) => super::refuse_proposal(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<PerformanceAction>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let viewer = super::viewer(&ports, &workspace).await?;
        match manage_peers::withdraw(&ports, &workspace.tenant, &workspace.user, &viewer, id).await? {
            Ok(()) => inertia::flash("toast", "Usulan ditarik.")?,
            Err(refusal) => super::refuse_proposal(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod my_reviews {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CycleChoiceQuery;
    use crate::domains::performance::delivery::http::responses::{CycleOption, CycleView, ReviewTask};
    use crate::domains::performance::{manage_participants, ports, run_reviews};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<CycleChoiceQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let cycles = match viewer.employee_id {
            Some(me) => run_reviews::cycles_for(&ports, &workspace.tenant, me).await?,
            None => Vec::new(),
        };
        let chosen = match asked.cycle {
            Some(id) => Some(cycles.iter().find(|one| one.id == id).or_abort(404)?),
            None => cycles.iter().find(|one| one.status.takes_reviews()).or(cycles.first()),
        };
        let options: Vec<CycleOption> = cycles.iter().map(CycleOption::from).collect();
        let mut reviews = Vec::new();
        if let (Some(cycle), Some(me)) = (chosen, viewer.employee_id) {
            let people = manage_participants::people(&ports, scope).await?;
            reviews = run_reviews::mine(&ports, scope, cycle.id, me)
                .await?
                .iter()
                .map(|one| ReviewTask::of(one, &people))
                .collect::<Vec<_>>();
            // Their own first, then by name.
            reviews.sort_by(|left, right| {
                (
                    left.relation != crate::domains::performance::Relation::Own,
                    &left.name,
                    left.id,
                )
                    .cmp(&(
                        right.relation != crate::domains::performance::Relation::Own,
                        &right.name,
                        right.id,
                    ))
            });
        }

        Ok(inertia::render(
            "performance/MyReviews",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                has_record => viewer.employee_id.is_some(),
                cycles => options,
                cycle => chosen.cloned().map(CycleView::from),
                reviews => reviews,
            },
        ))
    }
}

pub mod reviews {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::ReviewForm;
    use crate::domains::performance::delivery::http::responses::{CycleView, GoalView, ReviewTask, ReviewedGoals};
    use crate::domains::performance::{manage_goals, manage_participants, ports, run_reviews};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let form = run_reviews::form(&ports, &workspace.tenant, &workspace.user, me, id)
            .await?
            .ok()
            .or_abort(404)?;
        let people = manage_participants::people(&ports, scope).await?;
        let goals = form.goals.as_ref().map(|(participant, goals)| ReviewedGoals {
            status: participant.plan.status,
            progress: manage_goals::progress(&form.cycle, goals).to_string(),
            goals: goals
                .iter()
                .map(|goal| GoalView::of(&form.cycle, goal, &[], &[], &people))
                .collect(),
        });
        let review = ReviewTask::of(&form.assignment, &people);
        let open = form.cycle.status.takes_reviews() && !form.assignment.submitted;

        Ok(inertia::render(
            "performance/ReviewForm",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                cycle => CycleView::from(form.cycle),
                review => review,
                open => open,
                competencies => form.competencies,
                answers => form.assignment.answers,
                goals => goals,
                self_assessment => form.self_assessment,
            },
        ))
    }

    /// Keeps what is written as a draft.
    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ReviewForm>,
    ) -> laravel::Result<Redirect> {
        let answers = form.written()?;
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        match run_reviews::write(&ports, &workspace.tenant, &workspace.user, me, id, answers, false).await? {
            Ok(()) => inertia::flash("toast", "Draf disimpan. Belum terkirim.")?,
            Err(refusal) => super::refuse_review(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod review_submissions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::ReviewForm;
    use crate::domains::performance::{ports, run_reviews};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ReviewForm>,
    ) -> laravel::Result<Redirect> {
        let answers = form.written()?;
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        match run_reviews::write(&ports, &workspace.tenant, &workspace.user, me, id, answers, true).await? {
            Ok(()) => inertia::flash("toast", "Penilaian terkirim.")?,
            Err(refusal) => super::refuse_review(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod cycle_results {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CycleChoiceQuery;
    use crate::domains::performance::delivery::http::responses::{
        CompletionView, CycleView, ScoreRow, SheetView, score_rows,
    };
    use crate::domains::performance::{manage_cycles, manage_participants, ports, run_reviews, score_reviews};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    /// Before reviews close only how many have answered is shown, never what they said.
    pub async fn show(
        workspace: Workspace,
        Params(id): Params<u64>,
        Query(asked): Query<CycleChoiceQuery>,
    ) -> laravel::Result<Page> {
        workspace.authorize(permission::PERFORMANCE_MANAGE).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let cycle = manage_cycles::find(&ports, scope, id).await?.or_abort(404)?;
        let ready = cycle.status.reviews_closed();
        let people = manage_participants::people(&ports, scope).await?;
        let mut completion: Vec<CompletionView> = run_reviews::completion(&ports, scope, &cycle)
            .await?
            .into_iter()
            .map(|(employee, counted)| CompletionView::of(employee, counted, &people))
            .collect();
        completion.sort_by(|left, right| {
            left.name
                .cmp(&right.name)
                .then(left.employee_id.cmp(&right.employee_id))
        });
        let mut rows: Vec<ScoreRow> = Vec::new();
        let mut sheet = None;
        if ready {
            let results = score_reviews::results(&ports, &workspace.tenant, &viewer, &cycle)
                .await?
                .ok()
                .or_abort(404)?;
            rows = score_rows(&results, &people);
            if let Some(employee) = asked.employee {
                let (result, changes) =
                    score_reviews::sheet(&ports, &workspace.tenant, &workspace.user, &viewer, &cycle, employee)
                        .await?
                        .ok()
                        .or_abort(404)?;
                sheet = Some(SheetView::of(result, changes, &people));
            }
        } else {
            laravel::abort_unless(asked.employee.is_none(), 404)?;
        }

        Ok(inertia::render(
            "performance/Results",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                cycle => CycleView::from(cycle),
                ready => ready,
                completion => completion,
                results => rows,
                sheet => sheet,
            },
        ))
    }
}

pub mod one_on_ones {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::{MeetingContentForm, MeetingForm};
    use crate::domains::performance::delivery::http::responses::{
        ActionView, CounterpartOption, MeetingRow, MeetingView,
    };
    use crate::domains::performance::{ActionStatus, manage_meetings, manage_participants, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let today = tenancy::today();
        let (mut meetings, mut actions, mut counterparts) = (Vec::new(), Vec::new(), Vec::new());
        if let Some(me) = viewer.employee_id {
            let people = manage_participants::people(&ports, scope).await?;
            let mine = manage_meetings::mine(&ports, scope, &workspace.user, me).await?;
            meetings = mine.iter().map(|one| MeetingRow::of(one, &people)).collect();
            let mut open: Vec<_> = mine
                .iter()
                .flat_map(|one| &one.items)
                .filter(|item| item.status == ActionStatus::Open && item.owner_employee_id == me)
                .collect();
            open.sort_by_key(|item| (item.due_on, item.id));
            actions = open
                .into_iter()
                .map(|item| ActionView::of(item, me, today, &people))
                .collect::<Vec<_>>();
            counterparts = manage_meetings::counterparts(&ports, scope, me)
                .await?
                .into_iter()
                .map(CounterpartOption::from)
                .collect::<Vec<_>>();
        }

        Ok(inertia::render(
            "performance/OneOnOnes",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                has_record => viewer.employee_id.is_some(),
                today => today.to_string(),
                meetings => meetings,
                actions => actions,
                counterparts => counterparts,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<MeetingForm>) -> laravel::Result<Redirect> {
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        match manage_meetings::schedule(&ports, &workspace.tenant, &workspace.user, me, form.scheduling()).await? {
            Ok(id) => {
                inertia::flash("toast", "Pertemuan dijadwalkan.")?;
                Ok(Redirect::to(format!("/performance/one-on-ones/{id}")).status(303))
            }
            Err(refusal) => {
                super::refuse_meeting(refusal)?;
                Ok(Redirect::back().status(303))
            }
        }
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let opened = manage_meetings::open(&ports, scope, &workspace.user, me, id)
            .await?
            .ok()
            .or_abort(404)?;
        let people = manage_participants::people(&ports, scope).await?;
        let today = tenancy::today();
        let actions: Vec<ActionView> = opened
            .items
            .iter()
            .map(|item| ActionView::of(item, me, today, &people))
            .collect();
        let meeting = MeetingView::of(&opened, &people);

        Ok(inertia::render(
            "performance/Meeting",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                today => today.to_string(),
                meeting => meeting,
                actions => actions,
                // `null` for the report, whatever the manager has written.
                private_notes => opened.private_note.or_else(|| {
                    (opened.side == crate::domains::performance::Side::Manager).then(String::new)
                }),
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<MeetingContentForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let revision = form.revision;
        let (tenant, user) = (&workspace.tenant, &workspace.user);
        match manage_meetings::write(&ports, tenant, user, me, id, revision, form.content()).await? {
            Ok(()) => inertia::flash("toast", "Catatan disimpan.")?,
            Err(refusal) => super::refuse_meeting(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod meeting_statuses {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::MeetingStatusForm;
    use crate::domains::performance::{manage_meetings, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<MeetingStatusForm>,
    ) -> laravel::Result<Redirect> {
        let status = form.chosen()?;
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        match manage_meetings::set_status(&ports, &workspace.tenant, &workspace.user, me, id, status).await? {
            Ok(()) => inertia::flash("toast", "Status pertemuan diperbarui.")?,
            Err(refusal) => super::refuse_meeting(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod private_notes {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::performance::delivery::http::requests::PrivateNoteForm;
    use crate::domains::performance::{MeetingRefusal, manage_meetings, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<PrivateNoteForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let body = form.private_notes.unwrap_or_default();
        match manage_meetings::keep_private_note(&ports, &workspace.tenant, &workspace.user, me, id, &body).await? {
            Ok(()) => inertia::flash("toast", "Catatan pribadi disimpan.")?,
            Err(MeetingRefusal::LongNotes) => invalid!(private_notes => "Catatan pribadi paling banyak 5000 karakter."),
            Err(refusal) => super::refuse_meeting(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod action_items {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::ActionItemForm;
    use crate::domains::performance::{manage_action_items, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(meeting): Params<u64>,
        Valid(form): Valid<ActionItemForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let (asked, key) = form.assigning();
        let (tenant, user) = (&workspace.tenant, &workspace.user);
        match manage_action_items::add(&ports, tenant, user, me, meeting, asked, key).await? {
            Ok(_) => inertia::flash("toast", "Action item ditambahkan.")?,
            Err(refusal) => super::refuse_meeting(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ActionItemForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let (asked, _) = form.assigning();
        match manage_action_items::change(&ports, &workspace.tenant, &workspace.user, me, id, asked).await? {
            Ok(()) => inertia::flash("toast", "Action item disimpan.")?,
            Err(refusal) => super::refuse_meeting(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod action_item_statuses {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::ActionStatusForm;
    use crate::domains::performance::{manage_action_items, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ActionStatusForm>,
    ) -> laravel::Result<Redirect> {
        let status = form.chosen()?;
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        match manage_action_items::set_status(&ports, &workspace.tenant, &workspace.user, me, id, status).await? {
            Ok(()) => inertia::flash("toast", "Status action item diperbarui.")?,
            Err(refusal) => super::refuse_meeting(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod feedback {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::{FeedbackForm, FeedbackQuery, PerformanceAction};
    use crate::domains::performance::delivery::http::responses::{FeedbackView, PersonOption};
    use crate::domains::performance::manage_feedback::Tab;
    use crate::domains::performance::{manage_feedback, manage_participants, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<FeedbackQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let tab = match asked.tab.as_deref() {
            Some(text) => Tab::parse(text).or_abort(404)?,
            None => Tab::Received,
        };
        let page = manage_feedback::list(&ports, scope, &workspace.user, viewer.employee_id, tab, asked.before).await?;
        let people = manage_participants::people(&ports, scope).await?;
        let items: Vec<FeedbackView> = page
            .items
            .into_iter()
            .map(|one| FeedbackView::of(one, &workspace.user.sub, viewer.manages, &people))
            .collect();
        let (mut recipients, mut has_reports) = (Vec::new(), false);
        if let Some(me) = viewer.employee_id {
            recipients = manage_feedback::recipients(&ports, scope, me)
                .await?
                .into_iter()
                .map(PersonOption::from)
                .collect::<Vec<_>>();
            has_reports = manage_feedback::has_reports(&ports, scope, me).await?;
        }

        Ok(inertia::render(
            "performance/Feedback",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                has_record => viewer.employee_id.is_some(),
                has_reports => has_reports,
                tab => match tab {
                    Tab::Sent => "sent",
                    Tab::Team => "team",
                    _ => "received",
                },
                items => items,
                next => page.next,
                older => asked.before.is_some(),
                recipients => recipients,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<FeedbackForm>) -> laravel::Result<Redirect> {
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        match manage_feedback::give(&ports, &workspace.tenant, &workspace.user, me, form.giving()?).await? {
            Ok(_) => inertia::flash("toast", "Terkirim.")?,
            Err(refusal) => super::refuse_feedback(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<PerformanceAction>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let manages = super::viewer(&ports, &workspace).await?.manages;
        match manage_feedback::remove(&ports, &workspace.tenant, &workspace.user, manages, id).await? {
            Ok(()) => inertia::flash("toast", "Dihapus.")?,
            Err(refusal) => super::refuse_feedback(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod kudos {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::FeedbackQuery;
    use crate::domains::performance::delivery::http::responses::{FeedbackView, PersonOption};
    use crate::domains::performance::manage_feedback::Tab;
    use crate::domains::performance::{manage_feedback, manage_participants, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<FeedbackQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let page = manage_feedback::list(
            &ports,
            scope,
            &workspace.user,
            viewer.employee_id,
            Tab::Kudos,
            asked.before,
        )
        .await?;
        let people = manage_participants::people(&ports, scope).await?;
        let items: Vec<FeedbackView> = page
            .items
            .into_iter()
            .map(|one| FeedbackView::of(one, &workspace.user.sub, viewer.manages, &people))
            .collect();
        let mut recipients = Vec::new();
        if let Some(me) = viewer.employee_id {
            recipients = manage_feedback::recipients(&ports, scope, me)
                .await?
                .into_iter()
                .map(PersonOption::from)
                .collect::<Vec<_>>();
        }

        Ok(inertia::render(
            "performance/Kudos",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                has_record => viewer.employee_id.is_some(),
                items => items,
                next => page.next,
                older => asked.before.is_some(),
                recipients => recipients,
            },
        ))
    }
}

pub mod committee_members {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::{CommitteeForm, PerformanceAction};
    use crate::domains::performance::{calibrate_results, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<CommitteeForm>,
    ) -> laravel::Result<Redirect> {
        let asked = form.appointing();
        match calibrate_results::appoint(&ports(), &workspace.tenant, &workspace.user, id, asked).await? {
            Ok(()) => inertia::flash("toast", "Komite disimpan.")?,
            Err(refusal) => super::refuse_calibration(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params((id, employee)): Params<(u64, u64)>,
        Valid(_): Valid<PerformanceAction>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize(permission::PERFORMANCE_MANAGE).await?;
        match calibrate_results::dismiss(&ports(), &workspace.tenant, &workspace.user, id, employee).await? {
            Ok(()) => inertia::flash("toast", "Anggota komite dikeluarkan.")?,
            Err(refusal) => super::refuse_calibration(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod calibration {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::{CalibrationForm, CycleChoiceQuery};
    use crate::domains::performance::delivery::http::responses::{
        CycleOption, CycleView, DistributionView, SheetView, score_rows,
    };
    use crate::domains::performance::{calibrate_results, manage_participants, ports, report_performance};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    /// The committee's table. To anyone not on a cycle's committee, that cycle is not there.
    pub async fn index(workspace: Workspace, Query(asked): Query<CycleChoiceQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let (tenant, user) = (&workspace.tenant, &workspace.user);
        let viewer = super::viewer(&ports, &workspace).await?;
        let cycles = match viewer.employee_id {
            Some(me) => calibrate_results::cycles_for(&ports, scope, user, me).await?,
            None => Vec::new(),
        };
        let chosen = match asked.cycle {
            Some(id) => Some(cycles.iter().find(|one| one.id == id).or_abort(404)?),
            None => cycles.first(),
        };
        let options: Vec<CycleOption> = cycles.iter().map(CycleOption::from).collect();
        let people = manage_participants::people(&ports, scope).await?;
        let (mut rows, mut distribution, mut departments) = (Vec::new(), Vec::new(), None);
        let mut person = None;
        if let (Some(cycle), Some(me)) = (chosen, viewer.employee_id) {
            let board = calibrate_results::board(&ports, tenant, user, me, cycle.id)
                .await?
                .ok()
                .or_abort(404)?;
            departments = board.departments;
            distribution = report_performance::distribution(&board.rows)
                .into_iter()
                .map(DistributionView::from)
                .collect();
            rows = score_rows(&board.rows, &people);
            if let Some(employee) = asked.employee {
                let (mut result, changes) = calibrate_results::detail(&ports, tenant, user, me, cycle.id, employee)
                    .await?
                    .ok()
                    .or_abort(404)?;
                // The committee weighs numbers; what was written is not for it.
                result
                    .sheet
                    .competencies
                    .iter_mut()
                    .for_each(|one| one.comments.clear());
                result.sheet.summaries.clear();
                person = Some(SheetView::of(result, changes, &people));
            }
        } else {
            laravel::abort_unless(asked.employee.is_none(), 404)?;
        }

        Ok(inertia::render(
            "performance/Calibration",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                cycles => options,
                cycle => chosen.cloned().map(CycleView::from),
                departments => departments,
                rows => rows,
                distribution => distribution,
                person => person,
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params((cycle, employee)): Params<(u64, u64)>,
        Valid(form): Valid<CalibrationForm>,
    ) -> laravel::Result<Redirect> {
        let asked = form.adjusting(employee)?;
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        match calibrate_results::calibrate(&ports, &workspace.tenant, &workspace.user, me, cycle, asked).await? {
            Ok(()) => inertia::flash("toast", "Kalibrasi disimpan.")?,
            Err(refusal) => super::refuse_calibration(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod my_result {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CycleChoiceQuery;
    use crate::domains::performance::delivery::http::responses::{CycleOption, CycleView, MyResultView};
    use crate::domains::performance::{ports, publish_results};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    /// A person's own published results. Before publication there is nothing.
    pub async fn show(workspace: Workspace, Query(asked): Query<CycleChoiceQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let mut mine = match viewer.employee_id {
            Some(me) => publish_results::mine(&ports, scope, me).await?,
            None => Vec::new(),
        };
        let options: Vec<CycleOption> = mine.iter().map(|(cycle, _)| CycleOption::from(cycle)).collect();
        let place = match asked.cycle {
            Some(id) => Some(mine.iter().position(|(cycle, _)| cycle.id == id).or_abort(404)?),
            None => (!mine.is_empty()).then_some(0),
        };
        let (mut cycle, mut result) = (None, None);
        if let Some(place) = place {
            let (chosen, found) = mine.swap_remove(place);
            cycle = Some(CycleView::from(chosen));
            result = Some(MyResultView::from(found));
        }

        Ok(inertia::render(
            "performance/MyResult",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                has_record => viewer.employee_id.is_some(),
                cycles => options,
                cycle => cycle,
                result => result,
            },
        ))
    }
}

pub mod result_acknowledgements {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::AcknowledgementForm;
    use crate::domains::performance::{ports, publish_results};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<AcknowledgementForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let me = super::viewer(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let response = form.response_text.unwrap_or_default();
        let (tenant, user) = (&workspace.tenant, &workspace.user);
        match publish_results::acknowledge(&ports, tenant, user, me, id, &response).await? {
            Ok(()) => inertia::flash("toast", "Terima kasih, hasil sudah Anda akui.")?,
            Err(refusal) => super::refuse_result(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

/// The reports of a cycle for this audience, as both the pages and the CSV files use them.
async fn reports_of(
    ports: &impl Ports,
    workspace: &Workspace,
    audience: &Audience,
    cycle: &Cycle,
    people: &People,
) -> laravel::Result<responses::Reports> {
    let (tenant, scope) = (&workspace.tenant, workspace.scope());
    let mut reports = responses::Reports {
        goals: responses::Reports::goals(report_performance::goal_completion(ports, tenant, audience, cycle).await?),
        ..responses::Reports::default()
    };
    let asked = !matches!(
        cycle.status,
        CycleStatus::Draft | CycleStatus::GoalSetting | CycleStatus::InProgress
    );
    if asked {
        reports.reviews =
            responses::Reports::reviews(report_performance::review_completion(ports, tenant, audience, cycle).await?);
        if audience.company {
            reports.responses = Some(responses::Reports::responses(
                report_performance::response_rates(ports, scope, cycle).await?,
            ));
        }
    }
    if report_performance::shows_scores(audience, cycle.status) {
        let results = Box::pin(report_performance::results(ports, tenant, audience, cycle)).await?;
        reports.distribution = Some(
            report_performance::distribution(&results)
                .into_iter()
                .map(responses::DistributionView::from)
                .collect(),
        );
        if audience.company {
            let gaps = report_performance::rater_gaps(ports, scope, cycle, &results).await?;
            reports.gaps = Some(responses::Reports::gaps(gaps, people));
        }
        reports.results = Some(responses::team_rows(&results, people, audience.company));
    }

    Ok(reports)
}

pub mod performance_reports {
    use laravel::http::{Download, IntoResponse, header};
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CycleChoiceQuery;
    use crate::domains::performance::delivery::http::responses::{CycleOption, CycleView, action_rows, report_rows};
    use crate::domains::performance::{manage_participants, ports, report_performance};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::csv_bytes;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<CycleChoiceQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let audience = report_performance::audience(&ports, scope, &viewer).await?;
        let cycles = report_performance::cycles(&ports, scope, &audience).await?;
        let chosen = match asked.cycle {
            Some(id) => Some(cycles.iter().find(|one| one.id == id).or_abort(404)?),
            None => cycles.first(),
        };
        let options: Vec<CycleOption> = cycles.iter().map(CycleOption::from).collect();
        let people = manage_participants::people(&ports, scope).await?;
        let reports = match chosen {
            Some(cycle) => Some(Box::pin(super::reports_of(&ports, &workspace, &audience, cycle, &people)).await?),
            None => None,
        };
        let actions = action_rows(
            report_performance::action_ageing(&ports, scope, &audience).await?,
            &people,
        );

        Ok(inertia::render(
            "performance/Reports",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                company => audience.company,
                has_audience => !audience.is_empty(),
                cycles => options,
                cycle => chosen.cloned().map(CycleView::from),
                reports => reports,
                actions => actions,
            },
        ))
    }

    /// One section as CSV. A section the person may not see, or that has no figures yet, is not
    /// there.
    pub async fn show(
        workspace: Workspace,
        Params(section): Params<String>,
        Query(asked): Query<CycleChoiceQuery>,
    ) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let audience = report_performance::audience(&ports, scope, &viewer).await?;
        laravel::abort_unless(!audience.is_empty(), 404)?;
        let people = manage_participants::people(&ports, scope).await?;
        let (mut reports, mut actions, mut cycle_id) = (Default::default(), Vec::new(), None);
        if section == "actions" {
            actions = action_rows(
                report_performance::action_ageing(&ports, scope, &audience).await?,
                &people,
            );
        } else {
            let cycles = report_performance::cycles(&ports, scope, &audience).await?;
            let cycle = cycles.iter().find(|one| Some(one.id) == asked.cycle).or_abort(404)?;
            cycle_id = Some(cycle.id);
            reports = Box::pin(super::reports_of(&ports, &workspace, &audience, cycle, &people)).await?;
        }
        let rows = report_rows(&section, &reports, &actions).or_abort(404)?;
        let contents = csv_bytes(&rows)?;
        let (tenant, user) = (&workspace.tenant, &workspace.user);
        report_performance::exported(&ports, tenant, user, &audience, &section, cycle_id).await?;
        let name = match cycle_id {
            Some(id) => format!("kinerja-{section}-{id}.csv"),
            None => format!("kinerja-{section}.csv"),
        };
        let mut response = Download::new(name, contents).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod nine_box {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::performance::delivery::http::requests::CycleChoiceQuery;
    use crate::domains::performance::delivery::http::responses::{CycleOption, CycleView, team_rows};
    use crate::domains::performance::{manage_participants, ports, report_performance};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    /// The nine boxes: for the company once reviews close, for a manager's team once published.
    pub async fn show(workspace: Workspace, Query(asked): Query<CycleChoiceQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let viewer = super::viewer(&ports, &workspace).await?;
        let audience = report_performance::audience(&ports, scope, &viewer).await?;
        let cycles: Vec<_> = report_performance::cycles(&ports, scope, &audience)
            .await?
            .into_iter()
            .filter(|cycle| report_performance::shows_scores(&audience, cycle.status))
            .collect();
        let chosen = match asked.cycle {
            Some(id) => Some(cycles.iter().find(|one| one.id == id).or_abort(404)?),
            None => cycles.first(),
        };
        let options: Vec<CycleOption> = cycles.iter().map(CycleOption::from).collect();
        let mut rows = Vec::new();
        if let Some(cycle) = chosen {
            let people = manage_participants::people(&ports, scope).await?;
            let results = report_performance::results(&ports, &workspace.tenant, &audience, cycle).await?;
            rows = team_rows(&results, &people, audience.company);
        }

        Ok(inertia::render(
            "performance/NineBox",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                company => audience.company,
                cycles => options,
                cycle => chosen.cloned().map(CycleView::from),
                rows => rows,
            },
        ))
    }
}
