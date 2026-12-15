//! What the organization's pages are given.

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::domains::organization::Audience;
use crate::domains::organization::manage_announcements::Managed;
use crate::domains::organization::read_announcements::Mine;
use crate::domains::organization::{
    Approval, Branch, Delegation, Department, LineKind, Person, Position, ReportingLine, Route, RouteProblem, RouteStep,
};

#[derive(Serialize)]
pub struct DepartmentView {
    pub id: u64,
    pub code: String,
    pub name: String,
    pub parent_id: Option<u64>,
    pub head_employee_id: Option<u64>,
    /// How many people's records name it.
    pub people: usize,
}

impl DepartmentView {
    pub fn of((department, people): (Department, usize)) -> Self {
        Self {
            id: department.id,
            code: department.code,
            name: department.name,
            parent_id: department.parent_id,
            head_employee_id: department.head_employee_id,
            people,
        }
    }
}

#[derive(Serialize)]
pub struct PositionView {
    pub id: u64,
    pub code: String,
    pub title: String,
    pub level: i64,
    pub department_id: Option<u64>,
    pub quota: Option<i64>,
    pub people: usize,
}

impl PositionView {
    pub fn of((position, people): (Position, usize)) -> Self {
        Self {
            id: position.id,
            code: position.code,
            title: position.title,
            level: position.level,
            department_id: position.department_id,
            quota: position.quota,
            people,
        }
    }
}

#[derive(Serialize)]
pub struct BranchView {
    pub id: u64,
    pub company: String,
    pub name: String,
}

impl From<Branch> for BranchView {
    fn from(branch: Branch) -> Self {
        Self {
            id: branch.id,
            company: branch.company,
            name: branch.name,
        }
    }
}

/// Someone still here, as far as the structure is concerned.
#[derive(Serialize)]
pub struct PersonView {
    pub id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub branch: Option<String>,
    pub has_account: bool,
}

impl From<Person> for PersonView {
    fn from(person: Person) -> Self {
        Self {
            id: person.id,
            number: person.number,
            name: person.name,
            department: person.department,
            position: person.position,
            branch: person.branch,
            has_account: person.user_id.is_some(),
        }
    }
}

/// Someone another may be named by, without where they sit.
#[derive(Serialize)]
pub struct ColleagueView {
    pub id: u64,
    pub number: String,
    pub name: String,
}

impl From<Person> for ColleagueView {
    fn from(person: Person) -> Self {
        Self {
            id: person.id,
            number: person.number,
            name: person.name,
        }
    }
}

#[derive(Serialize)]
pub struct DottedView {
    pub line_id: u64,
    pub manager_id: u64,
}

#[derive(Serialize)]
pub struct PlacedView {
    #[serde(flatten)]
    pub person: PersonView,
    pub manager_id: Option<u64>,
    pub matrix: Vec<DottedView>,
}

/// A line waiting to be decided.
#[derive(Serialize)]
pub struct LineView {
    pub id: u64,
    pub employee_id: u64,
    pub manager_id: Option<u64>,
    pub kind: LineKind,
    pub effective_from: Date,
    pub reason: String,
}

impl From<ReportingLine> for LineView {
    fn from(line: ReportingLine) -> Self {
        Self {
            id: line.id,
            employee_id: line.employee_id,
            manager_id: line.manager_id,
            kind: line.kind,
            effective_from: line.effective_from,
            reason: line.reason,
        }
    }
}

/// A proposed line as another system reads it back.
#[derive(Serialize)]
pub struct ApiLineView {
    #[serde(flatten)]
    line: LineView,
    prorate: bool,
    status: Approval,
}

impl From<ReportingLine> for ApiLineView {
    fn from(line: ReportingLine) -> Self {
        Self {
            prorate: line.prorate,
            status: line.approval,
            line: line.into(),
        }
    }
}

#[derive(Serialize)]
pub struct DelegationView {
    pub id: u64,
    pub manager_id: u64,
    pub delegate_id: u64,
    pub starts_on: Date,
    pub ends_on: Date,
    pub reason: String,
}

impl From<Delegation> for DelegationView {
    fn from(delegation: Delegation) -> Self {
        Self {
            id: delegation.id,
            manager_id: delegation.manager_id,
            delegate_id: delegation.delegate_id,
            starts_on: delegation.starts_on,
            ends_on: delegation.ends_on,
            reason: delegation.reason,
        }
    }
}

#[derive(Serialize)]
pub struct SpanView {
    pub manager_id: u64,
    pub direct: usize,
}

#[derive(Serialize)]
pub struct MatrixView {
    pub employee_id: u64,
    pub manager_id: u64,
}

#[derive(Serialize)]
pub struct ExceptionView {
    pub employee_id: u64,
    pub problems: Vec<RouteProblem>,
}

#[derive(Serialize)]
pub struct RouteView {
    pub employee_id: u64,
    pub steps: Vec<RouteStep>,
    pub problems: Vec<RouteProblem>,
}

impl RouteView {
    pub fn of((employee_id, route): (u64, Route)) -> Self {
        Self {
            employee_id,
            steps: route.steps,
            problems: route.problems,
        }
    }
}

#[derive(Serialize)]
pub struct MemberView {
    #[serde(flatten)]
    pub person: PersonView,
    pub kind: LineKind,
    pub route: Route,
}

#[derive(Serialize)]
pub struct PollView {
    pub question: String,
    pub options: Vec<String>,
    /// The reader's answer, as a place in `options`.
    pub choice: Option<usize>,
    /// Votes for each option, held back from a reader until they have answered.
    pub results: Option<Vec<u32>>,
}

/// An announcement as those it is meant for read it.
#[derive(Serialize)]
pub struct AnnouncementView {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub version: u32,
    pub published_at: Option<Timestamp>,
    pub read: bool,
    /// The attached file's name.
    pub attachment: Option<String>,
    pub poll: Option<PollView>,
}

impl From<Mine> for AnnouncementView {
    fn from(one: Mine) -> Self {
        Self {
            id: one.announcement.id,
            title: one.announcement.content.title,
            body: one.announcement.content.body,
            version: one.announcement.version,
            published_at: one.announcement.published_at,
            read: one.read,
            attachment: one.announcement.attachment.map(|attached| attached.name),
            poll: one.announcement.content.poll.map(|poll| PollView {
                question: poll.question,
                options: poll.options,
                choice: one.choice,
                results: one.results,
            }),
        }
    }
}

#[derive(Serialize)]
pub struct ReaderView {
    pub name: String,
    pub read_at: Timestamp,
}

/// An announcement as whoever keeps it sees it.
#[derive(Serialize)]
pub struct ManagedAnnouncementView {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub audience: &'static str,
    pub branch_id: Option<u64>,
    pub department: Option<String>,
    pub version: u32,
    /// `draft`, `scheduled`, `published` or `withdrawn`.
    pub status: &'static str,
    pub published_at: Option<Timestamp>,
    /// When a scheduled one goes out by itself.
    pub publish_at: Option<Timestamp>,
    pub attachment: Option<String>,
    pub poll: Option<PollView>,
    pub audience_count: usize,
    pub readers: Vec<ReaderView>,
}

impl From<Managed> for ManagedAnnouncementView {
    fn from(one: Managed) -> Self {
        let announcement = one.announcement;
        let status = if announcement.withdrawn_at.is_some() {
            "withdrawn"
        } else if announcement.published_at.is_some() {
            "published"
        } else if announcement.publish_at.is_some() {
            "scheduled"
        } else {
            "draft"
        };
        let audience = announcement.content.audience.kind();
        let (branch_id, department) = match announcement.content.audience {
            Audience::Company => (None, None),
            Audience::Branch { id } => (Some(id), None),
            Audience::Department { name } => (None, Some(name)),
        };

        Self {
            id: announcement.id,
            title: announcement.content.title,
            body: announcement.content.body,
            audience,
            branch_id,
            department,
            version: announcement.version,
            status,
            published_at: announcement.published_at,
            publish_at: announcement.publish_at,
            attachment: announcement.attachment.map(|attached| attached.name),
            poll: announcement.content.poll.map(|poll| PollView {
                question: poll.question,
                options: poll.options,
                choice: None,
                results: Some(one.votes),
            }),
            audience_count: one.audience_count,
            readers: one
                .readers
                .into_iter()
                .map(|(name, read_at)| ReaderView { name, read_at })
                .collect(),
        }
    }
}
