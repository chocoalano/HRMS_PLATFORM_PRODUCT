//! What the learning pages are given. Where a lesson's file is kept is never among it.

use std::collections::HashMap;

use laravel::time::civil::Date;
use serde::Serialize;

use crate::domains::lms::application::services::assign_courses::Enrollee;
use crate::domains::lms::application::services::manage_courses::{Detail, Summary};
use crate::domains::lms::application::services::report_learning::Report;
use crate::domains::lms::application::services::study::{Learning, Studying};
use crate::domains::lms::application::services::take_quiz::Sitting;
use crate::domains::lms::domain::policies::standing;
use crate::domains::lms::domain::{
    AssignmentRule, Certificate, Chapter, CourseVersion, Lesson, Outline, Progress, Question, Quiz, QuizStanding,
    RuleTarget, Source, policies,
};
use crate::domains::organization::Person;
use crate::shared::files::spreadsheet::safe_cell;

fn day(day: Option<Date>) -> Option<String> {
    day.map(|day| day.to_string())
}

/// What may be uploaded, so that the page can say so and check before sending.
#[derive(Serialize)]
pub struct Limits {
    pub video: u64,
    pub pdf: u64,
    pub presentation: u64,
}

impl Limits {
    pub fn current() -> Self {
        Self {
            video: policies::MAX_VIDEO_BYTES,
            pdf: policies::MAX_PDF_BYTES,
            presentation: policies::MAX_PRESENTATION_BYTES,
        }
    }
}

#[derive(Serialize)]
pub struct CourseRow {
    pub id: u64,
    pub title: String,
    pub version: u32,
    pub has_draft: bool,
    pub published: bool,
    pub archived: bool,
    pub mandatory: bool,
    pub due_days: Option<u32>,
    pub enrolled: usize,
    pub completed: usize,
}

impl From<Summary> for CourseRow {
    fn from(one: Summary) -> Self {
        Self {
            id: one.course.id,
            title: one.version.title,
            version: one.version.number,
            has_draft: one.has_draft,
            published: one.course.published_version_id.is_some(),
            archived: one.course.archived,
            mandatory: one.course.settings.mandatory,
            due_days: one.course.settings.due_days,
            enrolled: one.enrolled,
            completed: one.completed,
        }
    }
}

#[derive(Serialize)]
pub struct FileView {
    pub name: String,
    pub size: u64,
}

#[derive(Serialize)]
pub struct LessonView {
    pub id: u64,
    pub kind: &'static str,
    pub title: String,
    pub body: Option<String>,
    pub url: Option<String>,
    pub file: Option<FileView>,
}

impl From<&Lesson> for LessonView {
    fn from(lesson: &Lesson) -> Self {
        Self {
            id: lesson.id,
            kind: lesson.kind.as_str(),
            title: lesson.title.clone(),
            body: lesson.content.body.clone(),
            url: lesson.content.url.clone(),
            file: lesson.content.file.as_ref().map(|file| FileView {
                name: file.name.clone(),
                size: file.size,
            }),
        }
    }
}

#[derive(Serialize)]
pub struct ChapterView {
    pub id: u64,
    pub title: String,
    pub lessons: Vec<LessonView>,
}

impl From<&(Chapter, Vec<Lesson>)> for ChapterView {
    fn from((chapter, lessons): &(Chapter, Vec<Lesson>)) -> Self {
        Self {
            id: chapter.id,
            title: chapter.title.clone(),
            lessons: lessons.iter().map(LessonView::from).collect(),
        }
    }
}

#[derive(Serialize)]
pub struct VersionView {
    pub number: u32,
    pub title: String,
    pub description: String,
    pub chapters: Vec<ChapterView>,
}

impl From<&Outline> for VersionView {
    fn from(outline: &Outline) -> Self {
        Self {
            number: outline.version.number,
            title: outline.version.title.clone(),
            description: outline.version.description.clone(),
            chapters: outline.chapters.iter().map(ChapterView::from).collect(),
        }
    }
}

#[derive(Serialize)]
pub struct VersionRow {
    pub number: u32,
    pub status: &'static str,
    pub published_on: Option<String>,
}

impl From<&CourseVersion> for VersionRow {
    fn from(version: &CourseVersion) -> Self {
        Self {
            number: version.number,
            status: version.status.as_str(),
            published_on: day(version.published_on),
        }
    }
}

#[derive(Serialize)]
pub struct CourseView {
    pub id: u64,
    pub mandatory: bool,
    pub due_days: Option<u32>,
    pub certificate: bool,
    pub validity_months: Option<u32>,
    pub renew_days: u32,
    pub archived: bool,
    pub published_number: Option<u32>,
    pub draft: Option<VersionView>,
    pub published: Option<VersionView>,
    pub versions: Vec<VersionRow>,
    pub draft_quiz: Option<QuizView>,
    pub published_quiz: Option<QuizView>,
}

/// A quiz as L&D sees it, right answers and all. Nothing a learner asks for carries this.
#[derive(Serialize)]
pub struct QuizView {
    pub pass_score: u32,
    pub time_limit_minutes: Option<u32>,
    pub max_attempts: u32,
    pub draw: Option<u32>,
    pub question_ids: Vec<u64>,
    /// The published copies; empty for a draft.
    pub questions: Vec<QuestionView>,
}

impl QuizView {
    fn of(quiz: &Quiz, questions: Vec<QuestionView>) -> Self {
        Self {
            pass_score: quiz.settings.pass_score,
            time_limit_minutes: quiz.settings.time_limit_minutes,
            max_attempts: quiz.settings.max_attempts,
            draw: quiz.settings.draw,
            question_ids: quiz.question_ids.clone(),
            questions,
        }
    }
}

#[derive(Serialize)]
pub struct QuestionView {
    pub id: u64,
    pub kind: &'static str,
    pub topic: String,
    pub question: String,
    pub options: Vec<String>,
    pub correct: u8,
    pub archived: bool,
}

impl From<&Question> for QuestionView {
    fn from(one: &Question) -> Self {
        Self {
            id: one.id,
            kind: one.content.kind.as_str(),
            topic: one.content.topic.clone(),
            question: one.content.text.clone(),
            options: one.content.options.clone(),
            correct: one.content.correct,
            archived: one.archived,
        }
    }
}

impl From<&Detail> for CourseView {
    fn from(detail: &Detail) -> Self {
        Self {
            id: detail.course.id,
            mandatory: detail.course.settings.mandatory,
            due_days: detail.course.settings.due_days,
            certificate: detail.course.settings.certificate,
            validity_months: detail.course.settings.validity_months,
            renew_days: detail.course.settings.renew_days,
            archived: detail.course.archived,
            published_number: detail.published.as_ref().map(|outline| outline.version.number),
            draft: detail.draft.as_ref().map(VersionView::from),
            published: detail.published.as_ref().map(VersionView::from),
            versions: detail.versions.iter().map(VersionRow::from).collect(),
            draft_quiz: detail.draft_quiz.as_ref().map(|quiz| QuizView::of(quiz, Vec::new())),
            published_quiz: detail.published_quiz.as_ref().map(|(quiz, items)| {
                let questions = items
                    .iter()
                    .map(|item| QuestionView {
                        id: item.question_id,
                        kind: item.content.kind.as_str(),
                        topic: String::new(),
                        question: item.content.text.clone(),
                        options: item.content.options.clone(),
                        correct: item.content.correct,
                        archived: false,
                    })
                    .collect();
                QuizView::of(quiz, questions)
            }),
        }
    }
}

#[derive(Serialize)]
pub struct RuleView {
    pub id: u64,
    pub kind: &'static str,
    pub value: String,
    pub joined_since: Option<String>,
}

impl From<&AssignmentRule> for RuleView {
    fn from(rule: &AssignmentRule) -> Self {
        Self {
            id: rule.id,
            kind: rule.target.kind().as_str(),
            value: rule.target.value().to_owned(),
            joined_since: match rule.target {
                RuleTarget::NewHire { since } => Some(since.to_string()),
                _ => None,
            },
        }
    }
}

#[derive(Serialize)]
pub struct EnrolleeRow {
    pub id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    /// No longer working here: kept for the record, not expected to finish.
    pub left: bool,
    pub version: u32,
    pub source: &'static str,
    pub assigned_on: String,
    pub due_on: Option<String>,
    pub completed_on: Option<String>,
    pub status: &'static str,
    pub done: u32,
    pub total: u32,
    pub seconds: u32,
    pub round: u32,
    pub quiz: Option<Standing>,
    pub certificate_id: Option<u64>,
}

/// Where someone is with a quiz.
#[derive(Serialize)]
pub struct Standing {
    pub used: u32,
    pub allowed: u32,
    pub best: Option<u32>,
    pub passed: bool,
    pub exhausted: bool,
}

impl From<QuizStanding> for Standing {
    fn from(one: QuizStanding) -> Self {
        Self {
            used: one.used,
            allowed: one.allowed,
            best: one.best,
            passed: one.passed,
            exhausted: one.exhausted(),
        }
    }
}

impl EnrolleeRow {
    pub fn of(one: Enrollee, today: Date) -> Self {
        let left = one.person.as_ref().is_none_or(|person| person.has_left);
        let here = one.person.as_ref().is_some_and(Person::here);
        let (name, number, department) = one.person.map_or_else(
            || ("Karyawan terhapus".to_owned(), String::new(), None),
            |person| (person.name, person.number, person.department),
        );
        let enrollment = one.enrollment;
        let completed = enrollment.completed_on.is_some();
        // Whoever is not here is not late, and is only as far as they got.
        let due = enrollment.due_on.filter(|_| here);
        let status = standing(completed, one.started, due, today);

        Self {
            id: enrollment.id,
            name,
            number,
            department,
            left,
            version: one.version_number,
            source: enrollment.source.as_str(),
            assigned_on: enrollment.assigned_on.to_string(),
            due_on: day(enrollment.due_on),
            completed_on: day(enrollment.completed_on),
            status,
            done: one.done,
            total: one.total,
            seconds: one.seconds,
            round: enrollment.round,
            quiz: one.quiz.map(Standing::from),
            certificate_id: one.certificate.map(|certificate| certificate.id),
        }
    }
}

#[derive(Serialize)]
pub struct PersonOption {
    pub id: u64,
    pub name: String,
    pub number: String,
}

/// Those who may be assigned, by name.
pub fn assignable_people(people: &HashMap<u64, Person>) -> Vec<PersonOption> {
    let mut options: Vec<PersonOption> = people
        .values()
        .filter(|person| person.here())
        .map(|person| PersonOption {
            id: person.id,
            name: person.name.clone(),
            number: person.number.clone(),
        })
        .collect();
    options.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));

    options
}

/// The names in use on the records of people who work here, once each.
pub fn names_in_use(people: &HashMap<u64, Person>, of: impl Fn(&Person) -> Option<&str>) -> Vec<String> {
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

#[derive(Serialize)]
pub struct LearningRow {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub mandatory: bool,
    pub version: u32,
    pub assigned_on: String,
    pub due_on: Option<String>,
    pub completed_on: Option<String>,
    pub status: &'static str,
    pub done: u32,
    pub total: u32,
    pub seconds: u32,
    pub round: u32,
    /// Assigned again because a certificate was running out.
    pub renewal: bool,
    pub quiz: Option<Standing>,
    pub certificate_id: Option<u64>,
}

impl LearningRow {
    pub fn of(one: Learning, today: Date) -> Self {
        let enrollment = one.enrollment;

        Self {
            id: enrollment.id,
            title: one.version.title,
            description: one.version.description,
            mandatory: one.mandatory,
            version: one.version.number,
            assigned_on: enrollment.assigned_on.to_string(),
            due_on: day(enrollment.due_on),
            completed_on: day(enrollment.completed_on),
            status: standing(enrollment.completed_on.is_some(), one.started, enrollment.due_on, today),
            done: one.done,
            total: one.total,
            seconds: one.seconds,
            round: enrollment.round,
            renewal: enrollment.source == Source::Renewal,
            quiz: one.quiz.map(Standing::from),
            certificate_id: one.certificate_id,
        }
    }
}

#[derive(Serialize)]
pub struct OutlineLesson {
    pub id: u64,
    pub kind: &'static str,
    pub title: String,
    pub done: bool,
}

#[derive(Serialize)]
pub struct OutlineChapter {
    pub id: u64,
    pub title: String,
    pub lessons: Vec<OutlineLesson>,
}

/// The lesson being studied.
#[derive(Serialize)]
pub struct OpenLesson {
    #[serde(flatten)]
    pub lesson: LessonView,
    pub done: bool,
    pub seconds: u32,
}

#[derive(Serialize)]
pub struct PlayerView {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub mandatory: bool,
    pub due_on: Option<String>,
    pub completed_on: Option<String>,
    pub chapters: Vec<OutlineChapter>,
    pub lesson: Option<OpenLesson>,
    pub quiz: Option<Standing>,
}

impl PlayerView {
    /// `asked` is the lesson to open; without one, or with one that is not here, the first that is
    /// still to be done.
    pub fn of(studying: &Studying, asked: Option<u64>) -> Self {
        let progress: HashMap<u64, &Progress> = studying.progress.iter().map(|one| (one.lesson_id, one)).collect();
        let done = |id: u64| progress.get(&id).is_some_and(|one| one.completed_on.is_some());
        let lessons: Vec<&Lesson> = studying.outline.lessons().collect();
        let open = lessons
            .iter()
            .find(|lesson| Some(lesson.id) == asked)
            .or_else(|| lessons.iter().find(|lesson| !done(lesson.id)))
            .or_else(|| lessons.first())
            .map(|lesson| OpenLesson {
                lesson: LessonView::from(*lesson),
                done: done(lesson.id),
                seconds: progress.get(&lesson.id).map_or(0, |one| one.seconds),
            });
        let version = &studying.outline.version;

        Self {
            id: studying.enrollment.id,
            title: version.title.clone(),
            description: version.description.clone(),
            mandatory: studying.mandatory,
            due_on: day(studying.enrollment.due_on),
            completed_on: day(studying.enrollment.completed_on),
            chapters: studying
                .outline
                .chapters
                .iter()
                .map(|(chapter, lessons)| OutlineChapter {
                    id: chapter.id,
                    title: chapter.title.clone(),
                    lessons: lessons
                        .iter()
                        .map(|lesson| OutlineLesson {
                            id: lesson.id,
                            kind: lesson.kind.as_str(),
                            title: lesson.title.clone(),
                            done: done(lesson.id),
                        })
                        .collect(),
                })
                .collect(),
            lesson: open,
            quiz: studying.quiz.map(Standing::from),
        }
    }
}

/// A question as a learner is asked it: nothing of which answer is right.
#[derive(Serialize)]
pub struct AskedQuestion {
    pub item: u64,
    pub kind: &'static str,
    pub question: String,
    pub options: Vec<String>,
}

#[derive(Serialize)]
pub struct RunningView {
    pub id: u64,
    pub number: u32,
    pub remaining_seconds: Option<i64>,
    pub questions: Vec<AskedQuestion>,
}

#[derive(Serialize)]
pub struct PastView {
    pub number: u32,
    pub expired: bool,
    pub percent: u32,
    pub passed: bool,
    pub on: String,
}

#[derive(Serialize)]
pub struct SittingView {
    pub enrollment_id: u64,
    pub title: String,
    pub pass_score: u32,
    pub time_limit_minutes: Option<u32>,
    pub questions: u32,
    pub standing: Standing,
    pub lessons_done: bool,
    pub completed_on: Option<String>,
    pub running: Option<RunningView>,
    pub past: Vec<PastView>,
}

impl From<Sitting> for SittingView {
    fn from(one: Sitting) -> Self {
        Self {
            enrollment_id: one.enrollment.id,
            title: one.title,
            pass_score: one.settings.pass_score,
            time_limit_minutes: one.settings.time_limit_minutes,
            questions: one.asked,
            standing: one.standing.into(),
            lessons_done: one.lessons_done,
            completed_on: day(one.enrollment.completed_on),
            running: one.running.map(|running| RunningView {
                id: running.id,
                number: running.number,
                remaining_seconds: running.remaining_seconds,
                questions: running
                    .questions
                    .into_iter()
                    .map(|shown| AskedQuestion {
                        item: shown.item,
                        kind: shown.kind.as_str(),
                        question: shown.text,
                        options: shown.options,
                    })
                    .collect(),
            }),
            past: one
                .past
                .into_iter()
                .map(|past| PastView {
                    number: past.number,
                    expired: past.expired,
                    percent: past.percent,
                    passed: past.passed,
                    on: past.on.to_string(),
                })
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct CertificateRow {
    pub id: u64,
    pub serial: String,
    pub employee_name: String,
    pub employee_number: String,
    pub course: String,
    pub version: u32,
    pub score: Option<u32>,
    pub issued_on: String,
    pub expires_on: Option<String>,
    pub expired: bool,
}

impl CertificateRow {
    pub fn of(one: Certificate, today: Date) -> Self {
        Self {
            id: one.id,
            serial: one.serial,
            employee_name: one.employee_name,
            employee_number: one.employee_number,
            course: one.course_title,
            version: one.version_number,
            score: one.score,
            issued_on: one.issued_on.to_string(),
            expires_on: day(one.expires_on),
            expired: one.expires_on.is_some_and(|day| day < today),
        }
    }
}

/// The share of what was assigned that is completed, in whole percent; `None` when nothing was.
fn rate(completed: u32, assigned: u32) -> Option<u32> {
    (assigned > 0).then(|| policies::percent(completed, assigned))
}

#[derive(Serialize)]
pub struct CourseFigures {
    pub course_id: u64,
    pub title: String,
    pub assigned: u32,
    pub completed: u32,
    pub overdue: u32,
    pub rate: Option<u32>,
}

#[derive(Serialize)]
pub struct QuizFigures {
    pub course_id: u64,
    pub title: String,
    pub takers: u32,
    pub passed: u32,
    pub attempts: u32,
    pub average: u32,
    pub pass_rate: Option<u32>,
}

#[derive(Serialize)]
pub struct PersonFigures {
    pub employee_id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub branch: Option<String>,
    pub left: bool,
    pub assigned: u32,
    pub completed: u32,
    pub overdue: u32,
    pub seconds: u64,
}

#[derive(Serialize)]
pub struct DepartmentFigures {
    pub department: Option<String>,
    pub people: u32,
    pub assigned: u32,
    pub completed: u32,
    pub rate: Option<u32>,
    pub seconds: u64,
    pub average_seconds: u64,
}

#[derive(Serialize)]
pub struct RecordFigures {
    pub enrollment_id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub branch: Option<String>,
    pub left: bool,
    pub course: String,
    pub version: u32,
    pub round: u32,
    pub status: &'static str,
    pub assigned_on: String,
    pub due_on: Option<String>,
    pub completed_on: Option<String>,
    pub score: Option<u32>,
    pub attempts: u32,
    pub serial: Option<String>,
    pub expires_on: Option<String>,
}

#[derive(Serialize)]
pub struct ExpiryFigures {
    pub certificate_id: u64,
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub course: String,
    pub issued_on: String,
    pub expires_on: String,
    pub days: i32,
    pub reassigned: bool,
    pub serial: Option<String>,
}

#[derive(Serialize)]
pub struct ReportView {
    pub courses: Vec<CourseFigures>,
    pub quizzes: Vec<QuizFigures>,
    pub people: Vec<PersonFigures>,
    pub departments: Vec<DepartmentFigures>,
    pub records: Vec<RecordFigures>,
    pub expiring: Vec<ExpiryFigures>,
}

impl From<Report> for ReportView {
    fn from(report: Report) -> Self {
        Self {
            courses: report
                .courses
                .into_iter()
                .map(|one| CourseFigures {
                    rate: rate(one.completed, one.assigned),
                    course_id: one.course_id,
                    title: one.title,
                    assigned: one.assigned,
                    completed: one.completed,
                    overdue: one.overdue,
                })
                .collect(),
            quizzes: report
                .quizzes
                .into_iter()
                .map(|one| QuizFigures {
                    pass_rate: rate(one.passed, one.takers),
                    course_id: one.course_id,
                    title: one.title,
                    takers: one.takers,
                    passed: one.passed,
                    attempts: one.attempts,
                    average: one.average,
                })
                .collect(),
            people: report
                .people
                .into_iter()
                .map(|one| PersonFigures {
                    employee_id: one.employee_id,
                    name: one.name,
                    number: one.number,
                    department: one.department,
                    branch: one.branch,
                    left: one.left,
                    assigned: one.assigned,
                    completed: one.completed,
                    overdue: one.overdue,
                    seconds: one.seconds,
                })
                .collect(),
            departments: report
                .departments
                .into_iter()
                .map(|one| DepartmentFigures {
                    rate: rate(one.completed, one.assigned),
                    average_seconds: one.seconds / u64::from(one.people.max(1)),
                    department: one.department,
                    people: one.people,
                    assigned: one.assigned,
                    completed: one.completed,
                    seconds: one.seconds,
                })
                .collect(),
            records: report
                .records
                .into_iter()
                .map(|one| RecordFigures {
                    enrollment_id: one.enrollment_id,
                    name: one.name,
                    number: one.number,
                    department: one.department,
                    branch: one.branch,
                    left: one.left,
                    course: one.course,
                    version: one.version,
                    round: one.round,
                    status: one.status,
                    assigned_on: one.assigned_on.to_string(),
                    due_on: day(one.due_on),
                    completed_on: day(one.completed_on),
                    score: one.score,
                    attempts: one.attempts,
                    serial: one.serial,
                    expires_on: day(one.expires_on),
                })
                .collect(),
            expiring: report
                .expiring
                .into_iter()
                .map(|one| ExpiryFigures {
                    certificate_id: one.certificate_id,
                    name: one.name,
                    number: one.number,
                    department: one.department,
                    course: one.course,
                    issued_on: one.issued_on.to_string(),
                    expires_on: one.expires_on.to_string(),
                    days: one.days,
                    reassigned: one.reassigned,
                    serial: one.serial,
                })
                .collect(),
        }
    }
}

/// A figure that may be missing, as a cell.
fn cell(value: Option<impl ToString>) -> String {
    value.map_or_else(String::new, |value| value.to_string())
}

/// Minutes, which a spreadsheet can add up.
fn minutes(seconds: u64) -> String {
    (seconds / 60).to_string()
}

fn status_word(status: &str) -> &'static str {
    match status {
        "done" => "Selesai",
        "overdue" => "Terlambat",
        "in_progress" => "Sedang berjalan",
        _ => "Belum mulai",
    }
}

fn place(value: Option<&str>) -> String {
    safe_cell(value.unwrap_or("Tanpa departemen"))
}

/// One section of the report as rows of a CSV file, header first. Every word that somebody typed
/// goes through `safe_cell`. `None` for a section that does not exist.
pub fn report_rows(section: &str, report: &ReportView, company: bool) -> Option<Vec<Vec<String>>> {
    let header = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    let mut rows = Vec::new();
    match section {
        "courses" => {
            rows.push(header(&[
                "Kursus",
                "Ditugaskan",
                "Selesai",
                "Terlambat",
                "Penyelesaian (%)",
            ]));
            rows.extend(report.courses.iter().map(|one| {
                vec![
                    safe_cell(&one.title),
                    one.assigned.to_string(),
                    one.completed.to_string(),
                    one.overdue.to_string(),
                    cell(one.rate),
                ]
            }));
        }
        "quizzes" => {
            rows.push(header(&[
                "Kursus",
                "Peserta kuis",
                "Lulus",
                "Percobaan",
                "Rata-rata nilai terbaik (%)",
                "Tingkat lulus (%)",
            ]));
            rows.extend(report.quizzes.iter().map(|one| {
                vec![
                    safe_cell(&one.title),
                    one.takers.to_string(),
                    one.passed.to_string(),
                    one.attempts.to_string(),
                    one.average.to_string(),
                    cell(one.pass_rate),
                ]
            }));
        }
        "people" => {
            rows.push(header(&[
                "Nomor",
                "Nama",
                "Departemen",
                "Cabang",
                "Ditugaskan",
                "Selesai",
                "Terlambat",
                "Waktu belajar (menit)",
            ]));
            rows.extend(report.people.iter().map(|one| {
                vec![
                    safe_cell(&one.number),
                    safe_cell(&one.name),
                    place(one.department.as_deref()),
                    safe_cell(one.branch.as_deref().unwrap_or_default()),
                    one.assigned.to_string(),
                    one.completed.to_string(),
                    one.overdue.to_string(),
                    minutes(one.seconds),
                ]
            }));
        }
        "departments" => {
            rows.push(header(&[
                "Departemen",
                "Karyawan",
                "Ditugaskan",
                "Selesai",
                "Penyelesaian (%)",
                "Waktu belajar (menit)",
                "Rata-rata per karyawan (menit)",
            ]));
            rows.extend(report.departments.iter().map(|one| {
                vec![
                    place(one.department.as_deref()),
                    one.people.to_string(),
                    one.assigned.to_string(),
                    one.completed.to_string(),
                    cell(one.rate),
                    minutes(one.seconds),
                    minutes(one.average_seconds),
                ]
            }));
        }
        "records" => {
            let mut names = vec![
                "Nomor",
                "Nama",
                "Departemen",
                "Cabang",
                "Kursus",
                "Versi",
                "Putaran",
                "Status",
                "Ditugaskan",
                "Tenggat",
                "Selesai",
                "Nilai kuis (%)",
                "Percobaan",
                "Sertifikat berlaku sampai",
            ];
            if company {
                names.push("Nomor seri sertifikat");
            }
            rows.push(header(&names));
            rows.extend(report.records.iter().map(|one| {
                let mut row = vec![
                    safe_cell(&one.number),
                    safe_cell(&one.name),
                    place(one.department.as_deref()),
                    safe_cell(one.branch.as_deref().unwrap_or_default()),
                    safe_cell(&one.course),
                    one.version.to_string(),
                    one.round.to_string(),
                    status_word(one.status).to_owned(),
                    one.assigned_on.clone(),
                    cell(one.due_on.as_deref()),
                    cell(one.completed_on.as_deref()),
                    cell(one.score),
                    one.attempts.to_string(),
                    cell(one.expires_on.as_deref()),
                ];
                if company {
                    row.push(cell(one.serial.as_deref()));
                }
                row
            }));
        }
        "certificates" => {
            let mut names = vec![
                "Nomor",
                "Nama",
                "Departemen",
                "Kursus",
                "Diterbitkan",
                "Berlaku sampai",
                "Sisa hari",
                "Ditugaskan ulang",
            ];
            if company {
                names.push("Nomor seri sertifikat");
            }
            rows.push(header(&names));
            rows.extend(report.expiring.iter().map(|one| {
                let mut row = vec![
                    safe_cell(&one.number),
                    safe_cell(&one.name),
                    place(one.department.as_deref()),
                    safe_cell(&one.course),
                    one.issued_on.clone(),
                    one.expires_on.clone(),
                    one.days.to_string(),
                    if one.reassigned { "Ya" } else { "Belum" }.to_owned(),
                ];
                if company {
                    row.push(cell(one.serial.as_deref()));
                }
                row
            }));
        }
        _ => return None,
    }

    Some(rows)
}
