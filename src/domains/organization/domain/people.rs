//! The people the structure is about. Their records belong to whoever keeps employees; this is
//! what the organization needs to know of each.

use laravel::time::civil::Date;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub id: u64,
    pub number: String,
    pub name: String,
    pub department: Option<String>,
    pub position: Option<String>,
    pub branch: Option<String>,
    /// The branch of the structure their record points to, when it points to one.
    pub branch_id: Option<u64>,
    /// The account they sign in with, once linked.
    pub user_id: Option<u64>,
    pub has_left: bool,
    /// Taken on, with a first day still to come: part of the records, not yet of the workforce.
    pub incoming: bool,
    /// Their account may not sign in now.
    pub suspended: bool,
    pub joined_on: Option<Date>,
    /// The first day they are no longer employed, once they have left.
    pub left_on: Option<Date>,
    /// The kind of agreement they work under, as employees record it.
    pub employment_type: Option<String>,
}

impl Person {
    /// Whether they work here today: not left, and not still waiting for their first day.
    pub const fn here(&self) -> bool {
        !self.has_left && !self.incoming
    }

    /// The first day they may no longer be asking for anything: the day they left, or today while
    /// their account may not sign in. `None` while they may.
    pub fn stopped_on(&self, today: Date) -> Option<Date> {
        if self.has_left {
            Some(self.left_on.unwrap_or(Date::MIN))
        } else {
            self.suspended.then_some(today)
        }
    }
}

/// A part of the structure that records name in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Department,
    Position,
}

/// Whether two names of a department or position are the same one.
pub fn same_name(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}
