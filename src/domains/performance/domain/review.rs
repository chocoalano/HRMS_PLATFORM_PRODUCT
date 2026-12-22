//! Reviews: who reviews whom, what they answer, the peers a person proposes, and what is made of the
//! answers. What a peer or a subordinate sends is kept without anything that says who sent it.

use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};

use super::Decimal;

/// How the reviewer stands to the person reviewed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    #[serde(rename = "self")]
    Own,
    Manager,
    Peer,
    Subordinate,
}

impl Relation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Own => "self",
            Self::Manager => "manager",
            Self::Peer => "peer",
            Self::Subordinate => "subordinate",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Own, Self::Manager, Self::Peer, Self::Subordinate]
            .into_iter()
            .find(|one| one.as_str() == text)
    }

    /// Whether what this one answers is kept without their name.
    pub const fn anonymous(self) -> bool {
        matches!(self, Self::Peer | Self::Subordinate)
    }
}

/// Whose answers a figure is made of. `Colleagues` is peers and subordinates together, when one of
/// the two is too small to stand alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    #[serde(rename = "self")]
    Own,
    Manager,
    Peer,
    Subordinate,
    Colleagues,
}

impl From<Relation> for Group {
    fn from(relation: Relation) -> Self {
        match relation {
            Relation::Own => Self::Own,
            Relation::Manager => Self::Manager,
            Relation::Peer => Self::Peer,
            Relation::Subordinate => Self::Subordinate,
        }
    }
}

/// What one reviewer says of one competency.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating {
    pub competency_id: u64,
    /// A point of the scale from 1 to 5; a draft may leave it out.
    pub score: Option<u32>,
    pub comment: String,
}

/// What one reviewer answers about one person.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answers {
    pub ratings: Vec<Rating>,
    pub summary: String,
}

/// One person asked to review another.
#[derive(Clone, Debug)]
pub struct Assignment {
    pub id: u64,
    pub cycle_id: u64,
    pub subject_employee_id: u64,
    pub reviewer_employee_id: u64,
    pub relation: Relation,
    pub submitted: bool,
    /// The draft, or what was sent when it is kept under the reviewer's name.
    pub answers: Option<Answers>,
    /// The account that wrote the draft.
    pub drafted_by: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct NewAssignment {
    pub subject_employee_id: u64,
    pub reviewer_employee_id: u64,
    pub relation: Relation,
}

/// What a peer or a subordinate sent. Nothing here says who, or when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub relation: Relation,
    pub answers: Answers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    Proposed,
    Approved,
    Rejected,
}

/// A peer the person reviewed asked for, which their manager answers.
#[derive(Clone, Debug)]
pub struct PeerProposal {
    pub id: u64,
    pub cycle_id: u64,
    pub subject_employee_id: u64,
    pub peer_employee_id: u64,
    pub status: ProposalStatus,
}

/// The sums of one relation's answers: `points` over `ratings` scores given in `responses` reviews.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupScore {
    pub relation: Relation,
    /// The relation's share in the cycle's settings, in percent.
    pub weight: u32,
    pub responses: u32,
    pub points: u64,
    pub ratings: u64,
}

/// A group that may be shown, with the weight it counts for and its mean score from 1 to 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownGroup {
    pub group: Group,
    pub weight: u32,
    pub responses: u32,
    /// None when the cycle asks only for words.
    pub score: Option<Decimal>,
}
