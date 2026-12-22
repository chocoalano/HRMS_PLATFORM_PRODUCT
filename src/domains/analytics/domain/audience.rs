//! How far a person's view reaches, widest first. The server derives it from what the person holds;
//! a request never names it.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    /// Everyone in the company.
    Company,
    /// The branches a grant names.
    Branches,
    /// The people of the department someone heads.
    Department,
    /// Those who report to someone today.
    Team,
    /// Only the person's own record.
    Own,
}

impl Audience {
    /// Whether a view this wide may see what needs at least `floor`.
    pub const fn reaches(self, floor: Self) -> bool {
        self as u8 <= floor as u8
    }
}

/// What the server found out about a person, from what they hold and from the structure. Never from
/// a request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    /// They hold `analytics.view` and may sign in now.
    pub may_view: bool,
    /// A grant limits them to some branches.
    pub restricted: bool,
    /// They hold what reaches the whole company, and no grant limits them.
    pub company_reach: bool,
    pub heads_department: bool,
    /// Someone reports to them today.
    pub has_reports: bool,
}

/// The widest audience that applies, or none when the person may not look at all. Someone limited to
/// branches is never company-wide, whatever else they hold; only the widest is used, not a sum of
/// them, so that a second hat cannot widen a limit.
pub const fn audience_of(reach: &Reach) -> Option<Audience> {
    if !reach.may_view {
        return None;
    }

    Some(if reach.restricted {
        Audience::Branches
    } else if reach.company_reach {
        Audience::Company
    } else if reach.heads_department {
        Audience::Department
    } else if reach.has_reports {
        Audience::Team
    } else {
        Audience::Own
    })
}
