//! The rules of learning, with no database and no HTTP.

use std::collections::{HashMap, HashSet};

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use url::Url;

use super::{
    Attempt, AttemptStatus, CourseRefusal, CourseSettings, LessonKind, Outline, Presented, Progress, QuestionContent,
    QuestionKind, QuestionRefusal, QuizItem, QuizRefusal, QuizSettings, QuizStanding, RuleTarget,
};
use crate::domains::organization::{Person, same_name};

pub const MAX_TITLE: usize = 150;
pub const MAX_DESCRIPTION: usize = 2000;
pub const MAX_BODY: usize = 20_000;
pub const MAX_URL: usize = 2000;
/// A year is the longest a course may be given.
pub const MAX_DUE_DAYS: u32 = 365;
pub const MAX_VALIDITY_MONTHS: u32 = 120;
pub const MAX_RENEW_DAYS: u32 = 180;
/// Half a month: how far ahead a certificate may be renewed for each month it holds.
const RENEW_DAYS_A_MONTH: u32 = 15;

pub const MAX_QUESTION: usize = 1000;
pub const MAX_TOPIC: usize = 100;
pub const MAX_OPTION: usize = 300;
pub const MAX_OPTIONS: usize = 6;
pub const MAX_QUIZ_QUESTIONS: usize = 100;
pub const MAX_ATTEMPTS: u32 = 20;
pub const MAX_TIME_LIMIT: u32 = 240;
/// How long after the deadline answers are still taken, for the time they are on the way.
pub const SUBMIT_GRACE: i64 = 10;
/// A person is reminded this many days before a due date.
pub const DUE_SOON_DAYS: i32 = 3;
/// A certificate shows as running out this many days before it does.
pub const EXPIRING_DAYS: i32 = 90;
/// The characters of a certificate's serial number, without the dashes.
pub const SERIAL_LENGTH: usize = 16;

const MEGABYTE: u64 = 1024 * 1024;
pub const MAX_VIDEO_BYTES: u64 = 200 * MEGABYTE;
pub const MAX_PDF_BYTES: u64 = 25 * MEGABYTE;
pub const MAX_PRESENTATION_BYTES: u64 = 50 * MEGABYTE;

/// How often the page says someone is still studying, in seconds.
pub const BEAT_EVERY: u32 = 30;
/// A longer silence means they were away, and none of it counts.
const BEAT_GAP: i64 = 90;
/// The most one beat adds.
const BEAT_MOST: i64 = 45;

/// The most bytes a lesson's file may have. `0` for a lesson without one.
pub const fn max_bytes(kind: LessonKind) -> u64 {
    match kind {
        LessonKind::Video => MAX_VIDEO_BYTES,
        LessonKind::Pdf => MAX_PDF_BYTES,
        LessonKind::Presentation => MAX_PRESENTATION_BYTES,
        LessonKind::Link | LessonKind::Text => 0,
    }
}

/// A title as it is kept: one line, spaces collapsed.
pub fn title(typed: &str) -> Option<String> {
    let title = typed.split_whitespace().collect::<Vec<_>>().join(" ");

    (!title.is_empty() && title.chars().count() <= MAX_TITLE).then_some(title)
}

pub fn settings(settings: CourseSettings) -> Result<(), CourseRefusal> {
    match settings.due_days {
        None if settings.mandatory => return Err(CourseRefusal::NeedsDueDays),
        Some(days) if days == 0 || days > MAX_DUE_DAYS => return Err(CourseRefusal::BadDueDays),
        _ => {}
    }
    if settings
        .validity_months
        .is_some_and(|months| months == 0 || months > MAX_VALIDITY_MONTHS)
    {
        return Err(CourseRefusal::BadValidity);
    }
    if settings.renew_days > MAX_RENEW_DAYS {
        return Err(CourseRefusal::BadRenewDays);
    }
    if settings.certificate
        && let Some(months) = settings.validity_months
        && settings.renew_days > months * RENEW_DAYS_A_MONTH
    {
        return Err(CourseRefusal::RenewsTooSoon(months * RENEW_DAYS_A_MONTH));
    }

    Ok(())
}

/// A web address that a page may link to: `http` or `https` with a host, and nothing that would
/// run or open something else.
pub fn link(typed: &str) -> Option<String> {
    let typed = typed.trim();
    if typed.len() > MAX_URL {
        return None;
    }
    let url = Url::parse(typed).ok()?;
    let web = matches!(url.scheme(), "http" | "https");
    let plain = url.username().is_empty() && url.password().is_none();

    (web && plain && url.host_str().is_some_and(|host| !host.is_empty())).then(|| url.to_string())
}

/// The name a lesson's file is downloaded as: what it was called without its folders, unsafe
/// characters and claimed extension, under the extension its contents call for.
pub fn download_name(typed: &str, extension: &str) -> String {
    let name = typed.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem: String = stem
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '<' | '>' | ':' | '|' | '?' | '*'))
        .take(100)
        .collect();
    let stem = stem.trim().trim_matches('.').trim();

    format!("{}.{extension}", if stem.is_empty() { "materi" } else { stem })
}

/// Whether a version can be published: something to learn, and no chapter without it.
pub fn publishable(outline: &Outline) -> Result<(), CourseRefusal> {
    if outline.lessons().next().is_none() {
        return Err(CourseRefusal::NoLessons);
    }
    if outline.chapters.iter().any(|(_, lessons)| lessons.is_empty()) {
        return Err(CourseRefusal::EmptyChapter);
    }

    Ok(())
}

/// Whether a rule takes the person in. Someone who has left, or has not started, is never taken in.
pub fn matches(target: &RuleTarget, person: &Person) -> bool {
    let is = |held: Option<&str>, wanted: &str| held.is_some_and(|held| same_name(held, wanted));

    person.here()
        && match target {
            RuleTarget::Department(name) => is(person.department.as_deref(), name),
            RuleTarget::Branch(name) => is(person.branch.as_deref(), name),
            RuleTarget::Position(name) => is(person.position.as_deref(), name),
            RuleTarget::NewHire { since } => person.joined_on.is_some_and(|joined| joined >= *since),
        }
}

/// The day a course assigned on `assigned_on` has to be done by.
pub fn due_on(assigned_on: Date, due_days: Option<u32>) -> Option<Date> {
    let days = i64::from(due_days?);

    assigned_on.checked_add(laravel::time::ToSpan::days(days)).ok()
}

/// The seconds of study one beat adds, after the last one this person sent from anywhere. The
/// page's word is never taken for how long: what is counted is the server's own clock between
/// beats, so that all of a person's courses together can never hold more time than has passed.
pub fn credit(last: Option<Timestamp>, now: Timestamp) -> u32 {
    let Some(last) = last else { return 0 };
    let gap = now.as_second() - last.as_second();
    if !(0..=BEAT_GAP).contains(&gap) {
        return 0;
    }

    u32::try_from(gap.min(BEAT_MOST)).unwrap_or(0)
}

/// Whether every lesson of the version has been marked done.
pub fn all_done(outline: &Outline, progress: &[Progress]) -> bool {
    let done: HashSet<u64> = progress
        .iter()
        .filter(|one| one.completed_on.is_some())
        .map(|one| one.lesson_id)
        .collect();

    outline.lessons().next().is_some() && outline.lessons().all(|lesson| done.contains(&lesson.id))
}

/// A question as it is kept: trimmed, with two to six different answers and one of them right.
/// True-or-false has its own two answers.
pub fn question(typed: QuestionContent) -> Result<QuestionContent, QuestionRefusal> {
    let text = typed.text.trim().to_owned();
    if text.is_empty() || text.chars().count() > MAX_QUESTION {
        return Err(QuestionRefusal::BadText);
    }
    let topic = typed.topic.split_whitespace().collect::<Vec<_>>().join(" ");
    if topic.chars().count() > MAX_TOPIC {
        return Err(QuestionRefusal::BadTopic);
    }
    let options: Vec<String> = match typed.kind {
        QuestionKind::Boolean => vec!["Benar".to_owned(), "Salah".to_owned()],
        QuestionKind::Choice => typed.options.iter().map(|option| option.trim().to_owned()).collect(),
    };
    let distinct: HashSet<String> = options.iter().map(|option| option.to_lowercase()).collect();
    let fine = |option: &String| !option.is_empty() && option.chars().count() <= MAX_OPTION;
    if !(2..=MAX_OPTIONS).contains(&options.len()) || !options.iter().all(fine) || distinct.len() != options.len() {
        return Err(QuestionRefusal::BadOptions);
    }
    if usize::from(typed.correct) >= options.len() {
        return Err(QuestionRefusal::BadCorrect);
    }

    Ok(QuestionContent {
        kind: typed.kind,
        topic,
        text,
        options,
        correct: typed.correct,
    })
}

pub fn quiz(settings: QuizSettings, chosen: usize) -> Result<(), QuizRefusal> {
    if !(1..=100).contains(&settings.pass_score) {
        return Err(QuizRefusal::BadPassScore);
    }
    if !(1..=MAX_ATTEMPTS).contains(&settings.max_attempts) {
        return Err(QuizRefusal::BadAttempts);
    }
    if settings
        .time_limit_minutes
        .is_some_and(|minutes| minutes == 0 || minutes > MAX_TIME_LIMIT)
    {
        return Err(QuizRefusal::BadTimeLimit);
    }
    if chosen == 0 || chosen > MAX_QUIZ_QUESTIONS {
        return Err(QuizRefusal::BadQuestions);
    }
    if settings
        .draw
        .is_some_and(|draw| draw == 0 || usize::try_from(draw).is_ok_and(|draw| draw > chosen))
    {
        return Err(QuizRefusal::BadDraw);
    }

    Ok(())
}

/// The answer each question of an attempt got, as the question numbers its answers, and how many
/// of them are right. `chosen` is by the place shown on the screen. A question left out, or a place
/// that was not shown, is a wrong answer; a question that was not asked counts for nothing.
pub fn grade(items: &[QuizItem], presented: &[Presented], chosen: &[(u64, u8)]) -> (Vec<(u64, Option<u8>)>, u32) {
    let chosen: HashMap<u64, u8> = chosen.iter().copied().collect();
    let mut correct = 0;
    let answers = presented
        .iter()
        .map(|one| {
            let answer = chosen
                .get(&one.item)
                .and_then(|place| one.order.get(usize::from(*place)))
                .copied();
            let right = items
                .iter()
                .find(|item| item.id == one.item)
                .is_some_and(|item| answer == Some(item.content.correct));
            correct += u32::from(right);

            (one.item, answer)
        })
        .collect();

    (answers, correct)
}

/// Reaching the pass score exactly passes. Compared in whole numbers, so nothing is lost to
/// rounding.
pub fn passes(correct: u32, total: u32, pass_score: u32) -> bool {
    total > 0 && u64::from(correct) * 100 >= u64::from(pass_score) * u64::from(total)
}

/// The score in percent, rounded down, so that a score shown as the pass score did pass.
pub fn percent(correct: u32, total: u32) -> u32 {
    u32::try_from(u64::from(correct) * 100 / u64::from(total.max(1))).unwrap_or(0)
}

/// Whether the time for an attempt has run out, past what answers need to arrive.
pub fn late(deadline: Option<Timestamp>, now: Timestamp) -> bool {
    deadline.is_some_and(|deadline| now.as_second() > deadline.as_second() + SUBMIT_GRACE)
}

/// The last day a certificate given on `issued_on` holds.
pub fn expires_on(issued_on: Date, months: Option<u32>) -> Option<Date> {
    let months = i64::from(months?);

    issued_on.checked_add(laravel::time::ToSpan::months(months)).ok()
}

/// Whether it is time to assign the course again: `renew_days` before the certificate runs out, or
/// any day after that.
pub fn renewal_due(expires_on: Date, renew_days: u32, today: Date) -> bool {
    expires_on
        .checked_sub(laravel::time::ToSpan::days(i64::from(renew_days)))
        .is_ok_and(|from| today >= from)
}

/// How many days ahead one certificate is renewed: what the course says, but never more than half
/// of what the certificate holds, for a course saved before that was refused.
pub fn renewal_window(issued_on: Date, expires_on: Date, renew_days: u32) -> u32 {
    let holds = u32::try_from(days_until(issued_on, expires_on)).unwrap_or(0);

    renew_days.min(holds / 2)
}

/// Days from `today` to `day`; negative once it has passed.
pub fn days_until(today: Date, day: Date) -> i32 {
    today.until(day).map_or(0, |span| span.get_days())
}

/// A serial number as it is printed and kept: capitals in groups of four.
pub fn serial(raw: &str) -> Option<String> {
    let plain: Vec<char> = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();

    (plain.len() == SERIAL_LENGTH && plain.iter().all(char::is_ascii_alphanumeric)).then(|| {
        plain
            .chunks(4)
            .map(|group| group.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("-")
    })
}

/// A day as people say it: `14 Desember 2026`.
pub fn spoken_day(day: Date) -> String {
    const MONTHS: [&str; 12] = [
        "Januari",
        "Februari",
        "Maret",
        "April",
        "Mei",
        "Juni",
        "Juli",
        "Agustus",
        "September",
        "Oktober",
        "November",
        "Desember",
    ];
    let month = usize::try_from(day.month()).ok().and_then(|month| month.checked_sub(1));
    let month = month.and_then(|month| MONTHS.get(month)).copied().unwrap_or_default();

    format!("{} {month} {}", day.day(), day.year())
}

/// Where these attempts, all of one enrolment, leave a person.
pub fn quiz_standing(settings: QuizSettings, attempts: &[Attempt], extra: u32) -> QuizStanding {
    QuizStanding {
        used: u32::try_from(attempts.len()).unwrap_or(u32::MAX),
        allowed: settings.max_attempts.saturating_add(extra),
        best: attempts
            .iter()
            .filter(|one| one.status == AttemptStatus::Submitted)
            .map(|one| percent(one.correct, one.total))
            .max(),
        passed: attempts.iter().any(|one| one.passed),
        open: attempts.iter().any(|one| one.status == AttemptStatus::Open),
    }
}

/// Where an enrolment stands on `today`.
pub fn standing(completed: bool, started: bool, due_on: Option<Date>, today: Date) -> &'static str {
    if completed {
        "done"
    } else if due_on.is_some_and(|day| day < today) {
        "overdue"
    } else if started {
        "in_progress"
    } else {
        "not_started"
    }
}
