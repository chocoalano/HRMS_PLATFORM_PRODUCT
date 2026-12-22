//! News from the company, and who it is meant for.

use std::collections::HashSet;
use std::ops::RangeInclusive;

use laravel::time::Timestamp;
use serde::Serialize;

use super::{Person, same_name};

pub const TITLE_MAX: usize = 150;
pub const BODY_MAX: usize = 5000;
pub const OPTION_MAX: usize = 100;
pub const OPTIONS: RangeInclusive<usize> = 2..=6;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Audience {
    Company,
    Branch { id: u64 },
    Department { name: String },
}

impl Audience {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Company => "company",
            Self::Branch { .. } => "branch",
            Self::Department { .. } => "department",
        }
    }

    /// Whether it is meant for this person. Nothing is meant for someone who has left or not started.
    pub fn includes(&self, person: &Person) -> bool {
        person.here()
            && match self {
                Self::Company => true,
                Self::Branch { id } => person.branch_id == Some(*id),
                Self::Department { name } => person.department.as_deref().is_some_and(|one| same_name(one, name)),
            }
    }
}

/// A question asked with an announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Poll {
    pub question: String,
    pub options: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollProblem {
    NoQuestion,
    Options,
}

impl Poll {
    /// What was typed: a question, and one option to a line. Neither is no poll.
    pub fn typed(question: &str, options: &str) -> Result<Option<Self>, PollProblem> {
        let question = question.trim();
        let options: Vec<String> = options
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        if question.is_empty() {
            return match options.is_empty() {
                true => Ok(None),
                false => Err(PollProblem::NoQuestion),
            };
        }
        let distinct: HashSet<String> = options.iter().map(|one| one.to_lowercase()).collect();
        let fits = OPTIONS.contains(&options.len())
            && distinct.len() == options.len()
            && options.iter().all(|one| one.chars().count() <= OPTION_MAX);

        fits.then(|| {
            Some(Self {
                question: question.to_owned(),
                options,
            })
        })
        .ok_or(PollProblem::Options)
    }

    /// Votes for each option. A choice the poll does not have is not counted.
    pub fn count(&self, choices: impl Iterator<Item = usize>) -> Vec<u32> {
        let mut counted = vec![0; self.options.len()];
        for choice in choices {
            if let Some(votes) = counted.get_mut(choice) {
                *votes += 1;
            }
        }

        counted
    }
}

/// A file kept with an announcement, and the name it was sent under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attached {
    pub path: String,
    pub name: String,
}

/// One person's answer to a poll, as a place among its options.
#[derive(Clone, Copy, Debug)]
pub struct Vote {
    pub announcement_id: u64,
    pub employee_id: u64,
    pub choice: usize,
}

/// What HR writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewAnnouncement {
    pub title: String,
    pub body: String,
    pub audience: Audience,
    pub poll: Option<Poll>,
}

#[derive(Clone, Debug)]
pub struct Announcement {
    pub id: u64,
    pub content: NewAnnouncement,
    /// Goes up with every change made after publishing, so that it is read again.
    pub version: u32,
    pub attachment: Option<Attached>,
    /// When a draft goes out by itself.
    pub publish_at: Option<Timestamp>,
    pub published_at: Option<Timestamp>,
    pub withdrawn_at: Option<Timestamp>,
}

impl Announcement {
    /// Whether those it is meant for can see it.
    pub const fn is_live(&self) -> bool {
        self.published_at.is_some() && self.withdrawn_at.is_none()
    }

    /// Whether it waits to go out and its time has come.
    pub fn is_due(&self, now: Timestamp) -> bool {
        self.published_at.is_none() && self.withdrawn_at.is_none() && self.publish_at.is_some_and(|at| at <= now)
    }

    /// What the bell calls this version of it.
    pub fn notice_key(&self) -> String {
        format!("announcement:{}:v{}", self.id, self.version)
    }
}

/// That someone opened a version. It says nothing about what they understood.
#[derive(Clone, Copy, Debug)]
pub struct Receipt {
    pub announcement_id: u64,
    pub employee_id: u64,
    pub version: u32,
    pub read_at: Timestamp,
}

#[cfg(test)]
mod tests {
    use super::{Poll, PollProblem};

    #[test]
    fn a_poll_is_a_question_and_two_to_six_different_options() {
        let poll = Poll::typed(" Hari? ", "Jumat\r\n\r\n Sabtu \n").unwrap().unwrap();

        assert_eq!(poll.question, "Hari?");
        assert_eq!(poll.options, ["Jumat", "Sabtu"]);
        assert_eq!(poll.count([1, 1, 0, 7].into_iter()), [1, 2]);
        assert_eq!(Poll::typed("", " "), Ok(None));
        assert_eq!(Poll::typed("", "Jumat\nSabtu"), Err(PollProblem::NoQuestion));
        for options in ["", "Jumat", "Jumat\njumat", "1\n2\n3\n4\n5\n6\n7"] {
            assert_eq!(Poll::typed("Hari?", options), Err(PollProblem::Options), "{options}");
        }
    }
}
