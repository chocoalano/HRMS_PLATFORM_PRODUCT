//! Which events a subscription asks for: every one (`*`), one by its exact name, or the actions of
//! one domain (`hrms.<domain>.*`), which stands for exactly one more part and its version. An event that a
//! newer version replaces is left out of those two: only a pattern that names it asks for it.

use crate::shared::events::catalog::{EVENTS, FREE_TEXT_EXCEPTIONS, superseded};
use crate::shared::events::version_of;

pub const EVERYTHING: &str = "*";
/// Patterns one subscription may hold.
pub const MAX_PATTERNS: usize = 20;

pub fn matches(pattern: &str, name: &str) -> bool {
    if pattern == EVERYTHING {
        return !superseded(name);
    }
    match pattern.strip_suffix(".*") {
        Some(stem) => {
            !superseded(name)
                && name
                    .strip_prefix(stem)
                    .and_then(|rest| rest.strip_prefix('.'))
                    .is_some_and(|rest| rest.split('.').count() == 2 && version_of(name).is_some())
        }
        None => pattern == name,
    }
}

/// The patterns as they are kept: trimmed, once each. `None` when there is none, there are too
/// many, or one of them asks for no event of the catalog.
pub fn tidy(patterns: &[String]) -> Option<Vec<String>> {
    let mut kept: Vec<String> = Vec::new();
    for pattern in patterns.iter().map(|pattern| pattern.trim()) {
        if !EVENTS.iter().any(|event| matches(pattern, event.name)) {
            return None;
        }
        if !kept.iter().any(|one| one == pattern) {
            kept.push(pattern.to_owned());
        }
    }

    (1..=MAX_PATTERNS).contains(&kept.len()).then_some(kept)
}

/// What a set of patterns would send away, so that whoever saves it can be told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    /// The data classes among the events asked for, sorted.
    pub classes: Vec<&'static str>,
    /// Events among them that carry what a person wrote.
    pub free_text: Vec<&'static str>,
}

pub fn coverage(patterns: &[String]) -> Coverage {
    let asked = |name: &str| patterns.iter().any(|pattern| matches(pattern, name));
    let mut classes: Vec<&'static str> = EVENTS
        .iter()
        .filter(|event| asked(event.name))
        .map(|event| event.class.as_str())
        .collect();
    classes.sort_unstable();
    classes.dedup();
    let free_text = FREE_TEXT_EXCEPTIONS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| asked(name))
        .collect();

    Coverage { classes, free_text }
}
