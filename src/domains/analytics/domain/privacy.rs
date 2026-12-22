//! A small group is not shown as a number: from a count of a few people, someone can be told. The
//! tenant sets how few (3 at the least, 5 unless it chose otherwise).

use serde::{Serialize, Serializer};

/// A count of people, or the fact that there are too few of them to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Exact(u64),
    /// Fewer than this many, and at least one.
    Below(u8),
}

impl Shown {
    /// The number, when it is not too few to say.
    pub const fn exact(self) -> Option<u64> {
        match self {
            Self::Exact(people) => Some(people),
            Self::Below(_) => None,
        }
    }

    /// What a person reads: the number, or `<5`.
    pub fn label(self) -> String {
        match self {
            Self::Exact(people) => people.to_string(),
            Self::Below(threshold) => format!("<{threshold}"),
        }
    }
}

impl Serialize for Shown {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Exact(people) => serializer.serialize_u64(*people),
            Self::Below(_) => serializer.serialize_str(&self.label()),
        }
    }
}

/// Whether a group of this many is too small to be shown. Nobody in a group singles nobody out.
pub const fn is_small(people: u64, threshold: u8) -> bool {
    people > 0 && people < threshold as u64
}

pub const fn shown(people: u64, threshold: u8) -> Shown {
    if is_small(people, threshold) {
        Shown::Below(threshold)
    } else {
        Shown::Exact(people)
    }
}

/// One group and how many are in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Cell {
    pub key: String,
    pub people: Shown,
}

/// The groups with the small ones hidden.
pub fn suppress<K: Into<String>>(cells: impl IntoIterator<Item = (K, u64)>, threshold: u8) -> Vec<Cell> {
    cells
        .into_iter()
        .map(|(key, people)| Cell {
            key: key.into(),
            people: shown(people, threshold),
        })
        .collect()
}
