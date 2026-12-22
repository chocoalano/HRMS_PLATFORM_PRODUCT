//! Learning: what L&D keeps, and what people study.

use laravel::validation::invalid;

use crate::domains::lms::{
    AssignRefusal, CourseRefusal, Learner, Ports, QuestionRefusal, QuizRefusal, StudyRefusal, TakeRefusal, study,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

/// Who is asking. Only someone who may see their own records has any learning of their own.
async fn learner(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Learner> {
    let employee_id = if workspace.can(permission::SELF_VIEW).await? {
        study::employee_of(ports, workspace.scope(), workspace.user.id).await?
    } else {
        None
    };

    Ok(Learner {
        employee_id,
        manages: workspace.can(permission::LMS_MANAGE).await?,
    })
}

/// The refusal as a message under the field that can put it right; `status` is shown at the top of
/// the page.
fn refuse_course(refusal: CourseRefusal) -> laravel::Result<()> {
    use CourseRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::BadTitle => invalid!(title => "Isi judul, paling banyak 150 karakter."),
        Refusal::LongDescription => invalid!(description => "Deskripsi paling banyak 2000 karakter."),
        Refusal::NeedsDueDays => invalid!(due_days => "Kursus wajib harus punya tenggat dalam hitungan hari."),
        Refusal::BadDueDays => invalid!(due_days => "Tenggat antara 1 dan 365 hari."),
        Refusal::Frozen => {
            invalid!(status => "Versi yang sudah terbit tidak bisa diubah. Buat versi baru untuk mengubah materi.")
        }
        Refusal::DraftExists => invalid!(status => "Sudah ada draf untuk kursus ini. Muat ulang halaman."),
        Refusal::NoDraft => invalid!(status => "Tidak ada draf. Muat ulang halaman."),
        Refusal::Published => {
            invalid!(status => "Kursus yang sudah pernah terbit tidak bisa dihapus. Arsipkan saja.")
        }
        Refusal::NeverPublished => {
            invalid!(status => "Kursus ini belum pernah terbit, jadi drafnya adalah kursusnya. Hapus kursusnya bila tidak dipakai.")
        }
        Refusal::NoLessons => invalid!(status => "Tambahkan sekurangnya satu materi sebelum menerbitkan."),
        Refusal::EmptyChapter => invalid!(status => "Ada bab tanpa materi. Isi atau hapus bab itu dulu."),
        Refusal::BadBody => invalid!(body => "Tulis isi materinya, paling banyak 20.000 karakter."),
        Refusal::BadLink => invalid!(url => "Tautan harus alamat web yang diawali http:// atau https://."),
        Refusal::FileRequired => invalid!(file => "Pilih berkas materinya."),
        Refusal::WrongFile => {
            invalid!(file => "Isi berkas tidak cocok dengan jenis materinya: video harus MP4, PDF harus PDF, presentasi harus PPTX atau ODP tanpa makro.")
        }
        Refusal::FileTooLarge => {
            invalid!(file => "Berkas melebihi batas: video 200 MB, PDF 25 MB, presentasi 50 MB.")
        }
        Refusal::BadValidity => invalid!(validity_months => "Masa berlaku antara 1 dan 120 bulan, atau kosongkan."),
        Refusal::BadRenewDays => invalid!(renew_days => "Isi antara 0 dan 180 hari."),
        Refusal::RenewsTooSoon(most) => {
            invalid!(renew_days => format!("Paling banyak setengah masa berlaku sertifikat, yaitu {most} hari."))
        }
        Refusal::QuestionGone => {
            invalid!(status => "Ada soal kuis yang sudah diarsipkan. Buka tab Kuis, pilih ulang soalnya, lalu simpan.")
        }
        Refusal::ShortQuiz => {
            invalid!(status => "Kuis meminta lebih banyak soal daripada yang dipilih. Perbaiki di tab Kuis.")
        }
    }
}

fn refuse_assignment(refusal: AssignRefusal) -> laravel::Result<()> {
    use AssignRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::NotPublished => invalid!(employee_ids => "Terbitkan kursusnya dulu, baru tugaskan."),
        Refusal::Archived => invalid!(status => "Kursus yang diarsipkan tidak bisa ditugaskan."),
        Refusal::NotEligible => {
            invalid!(employee_ids => "Ada karyawan yang sudah keluar, belum mulai, atau tidak ada.")
        }
        Refusal::AlreadyEnrolled => invalid!(employee_ids => "Semua karyawan itu sudah ditugasi kursus ini."),
        Refusal::BadDueDate => invalid!(due_on => "Tenggat tidak boleh di masa lalu."),
        Refusal::BadRule => invalid!(value => "Pilih nama departemen, cabang, atau jabatannya."),
        Refusal::DuplicateRule => invalid!(value => "Aturan itu sudah ada."),
        Refusal::Completed => {
            invalid!(status => "Penugasan yang sudah selesai tidak bisa dibatalkan.")
        }
        Refusal::AttemptsLeft => {
            invalid!(status => "Percobaan tambahan hanya untuk yang belum lulus dan sudah kehabisan percobaan.")
        }
        Refusal::VersionChanged => {
            invalid!(status => "Sudah ada versi yang lebih baru. Muat ulang halaman, lalu pindahkan lagi.")
        }
    }
}

fn refuse_question(refusal: QuestionRefusal) -> laravel::Result<()> {
    use QuestionRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::BadText => invalid!(question => "Tulis soalnya, paling banyak 1000 karakter."),
        Refusal::BadTopic => invalid!(topic => "Topik paling banyak 100 karakter."),
        Refusal::BadOptions => {
            invalid!(options => "Isi 2 sampai 6 pilihan yang berbeda, masing-masing paling banyak 300 karakter.")
        }
        Refusal::BadCorrect => invalid!(correct => "Tandai jawaban yang benar."),
    }
}

fn refuse_quiz(refusal: QuizRefusal) -> laravel::Result<()> {
    use QuizRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::Frozen => {
            invalid!(status => "Versi yang sudah terbit tidak bisa diubah. Buat versi baru untuk mengubah kuisnya.")
        }
        Refusal::BadPassScore => invalid!(pass_score => "Nilai lulus antara 1 dan 100."),
        Refusal::BadAttempts => invalid!(max_attempts => "Batas percobaan antara 1 dan 20."),
        Refusal::BadTimeLimit => invalid!(time_limit_minutes => "Batas waktu antara 1 dan 240 menit, atau kosongkan."),
        Refusal::BadQuestions => invalid!(question_ids => "Pilih 1 sampai 100 soal."),
        Refusal::BadDraw => {
            invalid!(draw => "Soal per percobaan antara 1 dan jumlah soal yang dipilih, atau kosongkan.")
        }
        Refusal::UnknownQuestion => {
            invalid!(question_ids => "Ada soal yang sudah diarsipkan atau tidak ada. Muat ulang halaman.")
        }
    }
}

fn refuse_take(refusal: TakeRefusal) -> laravel::Result<()> {
    match refusal {
        TakeRefusal::Unknown => laravel::abort_unless(false, 404),
        TakeRefusal::LessonsFirst => invalid!(quiz => "Tandai semua materi selesai dulu, baru kerjakan kuisnya."),
        TakeRefusal::Passed => invalid!(quiz => "Kuis ini sudah Anda lulusi."),
        TakeRefusal::NoAttemptsLeft => invalid!(quiz => "Percobaan Anda sudah habis. Hubungi L&D."),
        TakeRefusal::TimeUp => {
            invalid!(quiz => "Waktu percobaan ini sudah habis, jawabannya tidak diterima.")
        }
    }
}

fn refuse_study(refusal: StudyRefusal) -> laravel::Result<()> {
    match refusal {
        StudyRefusal::Unknown => laravel::abort_unless(false, 404),
        StudyRefusal::NotOpened => invalid!(lesson => "Buka materinya dulu sebelum menandai selesai."),
    }
}

pub mod courses {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::{CourseForm, DescriptionForm, LmsAction};
    use crate::domains::lms::delivery::http::responses::{
        CourseRow, CourseView, EnrolleeRow, Limits, QuestionView, RuleView, assignable_people, names_in_use,
    };
    use crate::domains::lms::{assign_courses, manage_courses, manage_questions, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::LMS_MANAGE).await?;
        let courses: Vec<CourseRow> = manage_courses::list(&ports(), workspace.scope())
            .await?
            .into_iter()
            .map(CourseRow::from)
            .collect();

        Ok(inertia::render(
            "lms/Courses",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                courses => courses,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<CourseForm>) -> laravel::Result<Redirect> {
        match manage_courses::create(&ports(), &workspace.tenant, &workspace.user, form.creating()).await? {
            Ok(id) => {
                inertia::flash("toast", "Draf kursus disimpan.")?;
                Ok(Redirect::to(format!("/lms/courses/{id}")).status(303))
            }
            Err(refusal) => {
                super::refuse_course(refusal)?;
                Ok(Redirect::back().status(303))
            }
        }
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::LMS_MANAGE).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let detail = manage_courses::detail(&ports, scope, id).await?.or_abort(404)?;
        let rules: Vec<RuleView> = assign_courses::rules(&ports, scope, id)
            .await?
            .iter()
            .map(RuleView::from)
            .collect();
        let today = tenancy::today();
        let mut enrollees: Vec<EnrolleeRow> = assign_courses::enrollees(&ports, scope, id)
            .await?
            .into_iter()
            .map(|one| EnrolleeRow::of(one, today))
            .collect();
        enrollees.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
        let movable = assign_courses::movable(&ports, scope, id).await?;
        let people = assign_courses::people(&ports, scope).await?;
        let bank: Vec<QuestionView> = manage_questions::list(&ports, scope)
            .await?
            .iter()
            .filter(|one| !one.archived)
            .map(QuestionView::from)
            .collect();

        Ok(inertia::render(
            "lms/CourseEditor",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                course => CourseView::from(&detail),
                rules => rules,
                enrollees => enrollees,
                movable => movable,
                people => assignable_people(&people),
                departments => names_in_use(&people, |person| person.department.as_deref()),
                branches => names_in_use(&people, |person| person.branch.as_deref()),
                positions => names_in_use(&people, |person| person.position.as_deref()),
                limits => Limits::current(),
                bank => bank,
                today => today.to_string(),
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DescriptionForm>,
    ) -> laravel::Result<Redirect> {
        let description = form.description.unwrap_or_default();
        let done = manage_courses::describe(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            id,
            &form.title,
            &description,
        )
        .await?;
        match done {
            Ok(()) => inertia::flash("toast", "Draf disimpan.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match manage_courses::remove(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => {
                inertia::flash("toast", "Kursus dihapus.")?;
                Ok(Redirect::to("/lms/courses").status(303))
            }
            Err(refusal) => {
                super::refuse_course(refusal)?;
                Ok(Redirect::back().status(303))
            }
        }
    }
}

pub mod course_settings {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::SettingsForm;
    use crate::domains::lms::{manage_courses, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<SettingsForm>,
    ) -> laravel::Result<Redirect> {
        let settings = form.settings();
        match manage_courses::set_settings(&ports(), &workspace.tenant, &workspace.user, id, settings).await? {
            Ok(()) => inertia::flash("toast", "Pengaturan kursus disimpan.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod course_archivals {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::ArchivalForm;
    use crate::domains::lms::{manage_courses, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ArchivalForm>,
    ) -> laravel::Result<Redirect> {
        let archived = form.archived.unwrap_or(false);
        match manage_courses::set_archived(&ports(), &workspace.tenant, &workspace.user, id, archived).await? {
            Ok(()) if archived => inertia::flash("toast", "Kursus diarsipkan.")?,
            Ok(()) => inertia::flash("toast", "Kursus dipakai lagi.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod course_versions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::LmsAction;
    use crate::domains::lms::{manage_courses, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match manage_courses::draft_version(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => inertia::flash("toast", "Draf versi baru dibuat.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match manage_courses::discard_draft(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => inertia::flash("toast", "Draf dibuang.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod course_publications {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::LmsAction;
    use crate::domains::lms::{manage_courses, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match manage_courses::publish(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(0) => inertia::flash("toast", "Versi diterbitkan.")?,
            Ok(assigned) => inertia::flash(
                "toast",
                format!("Versi diterbitkan. {assigned} karyawan mendapat penugasan."),
            )?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod chapters {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::{ChapterForm, LmsAction};
    use crate::domains::lms::{manage_content, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(course): Params<u64>,
        Valid(form): Valid<ChapterForm>,
    ) -> laravel::Result<Redirect> {
        match manage_content::add_chapter(&ports(), &workspace.tenant, &workspace.user, course, &form.title).await? {
            Ok(_) => inertia::flash("toast", "Bab ditambahkan.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ChapterForm>,
    ) -> laravel::Result<Redirect> {
        match manage_content::rename_chapter(&ports(), &workspace.tenant, &workspace.user, id, &form.title).await? {
            Ok(()) => inertia::flash("toast", "Bab disimpan.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match manage_content::remove_chapter(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => inertia::flash("toast", "Bab dan materinya dihapus.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod chapter_positions {
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::MoveForm;
    use crate::domains::lms::{manage_content, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<MoveForm>,
    ) -> laravel::Result<Redirect> {
        let up = form.up.unwrap_or(false);
        if let Err(refusal) = manage_content::move_chapter(&ports(), &workspace.tenant, &workspace.user, id, up).await?
        {
            super::refuse_course(refusal)?;
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod lessons {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::{LessonEditForm, LessonForm, LmsAction};
    use crate::domains::lms::{manage_content, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(chapter): Params<u64>,
        Valid(form): Valid<LessonForm>,
    ) -> laravel::Result<Redirect> {
        let draft = form.draft()?;
        match manage_content::add_lesson(&ports(), &workspace.tenant, &workspace.user, chapter, draft).await? {
            Ok(_) => inertia::flash("toast", "Materi ditambahkan.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<LessonEditForm>,
    ) -> laravel::Result<Redirect> {
        match manage_content::edit_lesson(&ports(), &workspace.tenant, &workspace.user, id, form.edit()).await? {
            Ok(()) => inertia::flash("toast", "Materi disimpan.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match manage_content::remove_lesson(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => inertia::flash("toast", "Materi dihapus.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod lesson_positions {
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::MoveForm;
    use crate::domains::lms::{manage_content, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<MoveForm>,
    ) -> laravel::Result<Redirect> {
        let up = form.up.unwrap_or(false);
        if let Err(refusal) = manage_content::move_lesson(&ports(), &workspace.tenant, &workspace.user, id, up).await? {
            super::refuse_course(refusal)?;
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod lesson_files {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::storage::{self, FileResponse};

    use crate::domains::lms::delivery::http::requests::LessonFileForm;
    use crate::domains::lms::{FileKind, manage_content, ports, study};
    use crate::shared::tenancy::workspace::Workspace;

    /// A lesson's file, served from the private disk to whoever may have it. A video plays where it
    /// is, in the parts the player asks for; everything else is downloaded. Either way the framework
    /// forbids the browser to guess another type or to run anything in it.
    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<FileResponse> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        let file = match study::lesson_file(&ports, workspace.scope(), &learner, id).await? {
            Ok(file) => file,
            Err(refusal) => {
                super::refuse_study(refusal)?;
                return Err(laravel::abort_with(404, "Berkas tidak ada."));
            }
        };
        let disk = storage::disk("local")?;
        let response = if file.mime == FileKind::Mp4.mime() {
            disk.response(&file.path)?
        } else {
            disk.download(&file.path)?
        };

        Ok(response.content_type(&file.mime).name(&file.name))
    }

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<LessonFileForm>,
    ) -> laravel::Result<Redirect> {
        let upload = form.upload();
        match manage_content::replace_file(&ports(), &workspace.tenant, &workspace.user, id, upload).await? {
            Ok(()) => inertia::flash("toast", "Berkas diganti.")?,
            Err(refusal) => super::refuse_course(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod assignment_rules {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::{LmsAction, RuleForm};
    use crate::domains::lms::{assign_courses, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(course): Params<u64>,
        Valid(form): Valid<RuleForm>,
    ) -> laravel::Result<Redirect> {
        let target = form.target()?;
        match assign_courses::add_rule(&ports(), &workspace.tenant, &workspace.user, course, target).await? {
            Ok(assigned) => inertia::flash(
                "toast",
                format!("Aturan disimpan. {assigned} karyawan mendapat penugasan sekarang."),
            )?,
            Err(refusal) => super::refuse_assignment(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match assign_courses::remove_rule(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => inertia::flash("toast", "Aturan dihapus. Yang sudah ditugasi tetap ditugasi.")?,
            Err(refusal) => super::refuse_assignment(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod enrollments {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::{EnrollmentForm, LmsAction};
    use crate::domains::lms::{assign_courses, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(course): Params<u64>,
        Valid(form): Valid<EnrollmentForm>,
    ) -> laravel::Result<Redirect> {
        let asked = form.assigning();
        match assign_courses::assign(&ports(), &workspace.tenant, &workspace.user, course, asked).await? {
            Ok(assigned) => inertia::flash("toast", format!("{assigned} karyawan ditugasi."))?,
            Err(refusal) => super::refuse_assignment(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match assign_courses::cancel(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => inertia::flash("toast", "Penugasan dibatalkan.")?,
            Err(refusal) => super::refuse_assignment(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod version_moves {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::VersionMoveForm;
    use crate::domains::lms::{assign_courses, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(course): Params<u64>,
        Valid(form): Valid<VersionMoveForm>,
    ) -> laravel::Result<Redirect> {
        let seen = u32::try_from(form.version).unwrap_or(u32::MAX);
        match assign_courses::move_learners(&ports(), &workspace.tenant, &workspace.user, course, seen).await? {
            Ok(0) => inertia::flash("toast", "Tidak ada peserta yang perlu dipindahkan.")?,
            Ok(moved) => inertia::flash("toast", format!("{moved} peserta dipindahkan ke versi {seen}."))?,
            Err(refusal) => super::refuse_assignment(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod my_learning {
    use laravel::inertia::{self, Page, props};

    use crate::domains::lms::delivery::http::responses::LearningRow;
    use crate::domains::lms::{ports, study};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        let today = tenancy::today();
        let courses: Vec<LearningRow> = match learner.employee_id {
            Some(employee) => study::my_learning(&ports, workspace.scope(), employee)
                .await?
                .into_iter()
                .map(|one| LearningRow::of(one, today))
                .collect(),
            None => Vec::new(),
        };

        Ok(inertia::render(
            "lms/MyLearning",
            props! {
                courses => courses,
                linked => learner.employee_id.is_some(),
            },
        ))
    }
}

pub mod learning {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::LessonQuery;
    use crate::domains::lms::delivery::http::responses::PlayerView;
    use crate::domains::lms::{policies, ports, study};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(
        workspace: Workspace,
        Params(id): Params<u64>,
        Query(asked): Query<LessonQuery>,
    ) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        let studying = match study::open(&ports, workspace.scope(), &learner, id).await? {
            Ok(studying) => studying,
            Err(refusal) => {
                super::refuse_study(refusal)?;
                return Err(laravel::abort_with(404, "Penugasan tidak ada."));
            }
        };

        Ok(inertia::render(
            "lms/Player",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                enrollment => PlayerView::of(&studying, asked.lesson),
                beat_every => policies::BEAT_EVERY,
            },
        ))
    }
}

/// Sent by the player while the person studies. What is counted is decided here, from the server's
/// own clock.
pub mod heartbeats {
    use laravel::http::Json;
    use laravel::prelude::*;
    use serde_json::{Value, json};

    use crate::domains::lms::delivery::http::requests::StudyAction;
    use crate::domains::lms::{ports, study};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params((enrollment, lesson)): Params<(u64, u64)>,
        Valid(_form): Valid<StudyAction>,
    ) -> laravel::Result<Json<Value>> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        let seconds = match study::beat(&ports, &workspace.tenant, &learner, enrollment, lesson).await? {
            Ok(seconds) => seconds,
            Err(refusal) => {
                super::refuse_study(refusal)?;
                return Err(laravel::abort_with(404, "Materi tidak ada."));
            }
        };

        Ok(Json(json!({ "seconds": seconds })))
    }
}

pub mod lesson_completions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::StudyAction;
    use crate::domains::lms::{Finished, ports, study};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params((enrollment, lesson)): Params<(u64, u64)>,
        Valid(_form): Valid<StudyAction>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        match study::finish(&ports, &workspace.tenant, &workspace.user, &learner, enrollment, lesson).await? {
            Ok(Finished::Course) => inertia::flash("toast", "Selamat, kursus ini sudah selesai.")?,
            Ok(Finished::QuizNext) => inertia::flash("toast", "Semua materi selesai. Lanjutkan ke kuis.")?,
            Ok(Finished::Lesson) => inertia::flash("toast", "Materi ditandai selesai.")?,
            Err(refusal) => super::refuse_study(refusal)?,
        }

        // The lesson just finished stays on screen, however the player was opened.
        Ok(Redirect::to(format!("/lms/learning/{enrollment}?lesson={lesson}")).status(303))
    }
}

pub mod questions {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::QuestionForm;
    use crate::domains::lms::delivery::http::responses::QuestionView;
    use crate::domains::lms::{manage_questions, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::LMS_MANAGE).await?;
        let questions: Vec<QuestionView> = manage_questions::list(&ports(), workspace.scope())
            .await?
            .iter()
            .map(QuestionView::from)
            .collect();

        Ok(inertia::render(
            "lms/QuestionBank",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                questions => questions,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<QuestionForm>) -> laravel::Result<Redirect> {
        let content = form.content()?;
        let key = form.client_key.filter(|key| !key.is_empty());
        match manage_questions::create(&ports(), &workspace.tenant, &workspace.user, content, key).await? {
            Ok(_) => inertia::flash("toast", "Soal disimpan.")?,
            Err(refusal) => super::refuse_question(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<QuestionForm>,
    ) -> laravel::Result<Redirect> {
        let content = form.content()?;
        match manage_questions::update(&ports(), &workspace.tenant, &workspace.user, id, content).await? {
            Ok(()) => inertia::flash("toast", "Soal disimpan.")?,
            Err(refusal) => super::refuse_question(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod question_archivals {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::ArchivalForm;
    use crate::domains::lms::{manage_questions, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ArchivalForm>,
    ) -> laravel::Result<Redirect> {
        let archived = form.archived.unwrap_or(false);
        match manage_questions::set_archived(&ports(), &workspace.tenant, &workspace.user, id, archived).await? {
            Ok(()) if archived => inertia::flash("toast", "Soal diarsipkan.")?,
            Ok(()) => inertia::flash("toast", "Soal dipakai lagi.")?,
            Err(refusal) => super::refuse_question(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

/// The quiz of a course's draft.
pub mod course_quizzes {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::{LmsAction, QuizForm};
    use crate::domains::lms::{manage_quizzes, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(course): Params<u64>,
        Valid(form): Valid<QuizForm>,
    ) -> laravel::Result<Redirect> {
        let settings = form.settings();
        let done = manage_quizzes::save(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            course,
            settings,
            form.question_ids,
        )
        .await?;
        match done {
            Ok(()) => inertia::flash("toast", "Kuis disimpan.")?,
            Err(refusal) => super::refuse_quiz(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(course): Params<u64>,
        Valid(_form): Valid<LmsAction>,
    ) -> laravel::Result<Redirect> {
        match manage_quizzes::remove(&ports(), &workspace.tenant, &workspace.user, course).await? {
            Ok(()) => inertia::flash("toast", "Kuis dihapus dari draf.")?,
            Err(refusal) => super::refuse_quiz(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

/// The learner's quiz page. It never carries which answer is right.
pub mod quiz {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::responses::SittingView;
    use crate::domains::lms::{ports, take_quiz};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        let sitting = match take_quiz::sitting(&ports, &workspace.tenant, &learner, id).await? {
            Ok(sitting) => sitting,
            Err(refusal) => {
                super::refuse_take(refusal)?;
                return Err(laravel::abort_with(404, "Kuis tidak ada."));
            }
        };

        Ok(inertia::render(
            "lms/Quiz",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                quiz => SittingView::from(sitting),
            },
        ))
    }
}

pub mod quiz_attempts {
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::StudyAction;
    use crate::domains::lms::{ports, take_quiz};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_form): Valid<StudyAction>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        if let Err(refusal) = take_quiz::start(&ports, &workspace.tenant, &workspace.user, &learner, id).await? {
            super::refuse_take(refusal)?;
        }

        Ok(Redirect::to(format!("/lms/learning/{id}/quiz")).status(303))
    }
}

pub mod quiz_submissions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::SubmissionForm;
    use crate::domains::lms::{ports, take_quiz};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params((enrollment, attempt)): Params<(u64, u64)>,
        Valid(form): Valid<SubmissionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        let chosen = form.chosen();
        let outcome = take_quiz::submit(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &learner,
            enrollment,
            attempt,
            &chosen,
        )
        .await?;
        match outcome {
            Ok(one) if one.passed => inertia::flash("toast", format!("Lulus dengan nilai {}%.", one.percent))?,
            Ok(one) => inertia::flash("toast", format!("Belum lulus, nilai {}%.", one.percent))?,
            Err(refusal) => super::refuse_take(refusal)?,
        }

        Ok(Redirect::to(format!("/lms/learning/{enrollment}/quiz")).status(303))
    }
}

/// One more attempt for someone who has none left.
pub mod extra_attempts {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::AttemptGrantForm;
    use crate::domains::lms::{ports, take_quiz};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(enrollment): Params<u64>,
        Valid(form): Valid<AttemptGrantForm>,
    ) -> laravel::Result<Redirect> {
        let seen = u32::try_from(form.allowed).unwrap_or(u32::MAX);
        match take_quiz::grant_attempt(&ports(), &workspace.tenant, &workspace.user, enrollment, seen).await? {
            Ok(()) => inertia::flash("toast", "Satu percobaan ditambahkan.")?,
            Err(refusal) => super::refuse_assignment(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod certificates {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::requests::SerialQuery;
    use crate::domains::lms::delivery::http::responses::CertificateRow;
    use crate::domains::lms::{certify, ports};
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    /// The person's own certificates, and the search by serial number.
    pub async fn index(workspace: Workspace, Query(asked): Query<SerialQuery>) -> laravel::Result<Page> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        laravel::abort_unless(learner.manages || learner.employee_id.is_some(), 404)?;
        let today = tenancy::today();
        let mine: Vec<CertificateRow> = match learner.employee_id {
            Some(employee) => certify::mine(&ports, workspace.scope(), employee)
                .await?
                .into_iter()
                .map(|one| CertificateRow::of(one, today))
                .collect(),
            None => Vec::new(),
        };
        let serial = asked
            .serial
            .map(|typed| typed.trim().to_owned())
            .filter(|typed| !typed.is_empty());
        let found = match &serial {
            Some(serial) => certify::lookup(&ports, workspace.scope(), &learner, serial)
                .await?
                .map(|one| CertificateRow::of(one, today)),
            None => None,
        };

        Ok(inertia::render(
            "lms/Certificates",
            props! {
                certificates => mine,
                searches => learner.manages,
                serial => serial,
                found => found,
            },
        ))
    }
}

pub mod certificate_files {
    use laravel::http::{Download, IntoResponse, header};
    use laravel::prelude::*;

    use crate::domains::lms::{certify, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        let (certificate, contents) = certify::file(&ports, &workspace.tenant, &workspace.user, &learner, id)
            .await?
            .or_abort(404)?;
        let mut response = Download::new(format!("sertifikat-{}.pdf", certificate.serial), contents).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod learning_reports {
    use laravel::http::{Download, IntoResponse, header};
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::lms::delivery::http::responses::{ReportView, report_rows};
    use crate::domains::lms::{ports, report_learning};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::csv_bytes;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        if !learner.manages {
            workspace.authorize(permission::SELF_VIEW).await?;
        }
        let audience = report_learning::audience(&ports, workspace.scope(), &learner).await?;
        let report = ReportView::from(report_learning::report(&ports, workspace.scope(), &audience).await?);

        Ok(inertia::render(
            "lms/Reports",
            props! {
                company => audience.company,
                has_audience => !audience.is_empty(),
                report => report,
            },
        ))
    }

    /// One section as CSV. Someone with nothing to report on has no section.
    pub async fn show(workspace: Workspace, Params(section): Params<String>) -> laravel::Result<Response> {
        let ports = ports();
        let learner = super::learner(&ports, &workspace).await?;
        let audience = report_learning::audience(&ports, workspace.scope(), &learner).await?;
        laravel::abort_unless(!audience.is_empty(), 404)?;
        let report = ReportView::from(report_learning::report(&ports, workspace.scope(), &audience).await?);
        let rows = report_rows(&section, &report, audience.company).or_abort(404)?;
        let contents = csv_bytes(&rows)?;
        report_learning::exported(&ports, &workspace.tenant, &workspace.user, &audience, &section).await?;
        let mut response = Download::new(format!("pembelajaran-{section}.csv"), contents).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}
