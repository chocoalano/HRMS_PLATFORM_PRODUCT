//! The rules of the structure, apart from HTTP and storage.

use super::{Department, DepartmentDetails, Person, Position, PositionDetails, StructureRefusal, same_name};

/// Whether `details` may be written as department `id`, or as a new one.
pub fn department_refusal(
    departments: &[Department],
    id: Option<u64>,
    details: &DepartmentDetails,
) -> Option<StructureRefusal> {
    let mut others = departments.iter().filter(|other| Some(other.id) != id);
    if others.clone().any(|other| same_name(&other.code, &details.code)) {
        return Some(StructureRefusal::CodeTaken);
    }
    if others.any(|other| !other.archived && same_name(&other.name, &details.name)) {
        return Some(StructureRefusal::NameTaken);
    }
    let mut above = details.parent_id;
    // Bounded, so that a loop already stored can't keep this going.
    for _ in 0..=departments.len() {
        let parent = above?;
        if Some(parent) == id {
            return Some(StructureRefusal::ParentLoop);
        }
        match departments.iter().find(|one| one.id == parent && !one.archived) {
            Some(one) => above = one.parent_id,
            None => return Some(StructureRefusal::ParentUnknown),
        }
    }

    Some(StructureRefusal::ParentLoop)
}

pub fn position_refusal(
    departments: &[Department],
    positions: &[Position],
    id: Option<u64>,
    details: &PositionDetails,
) -> Option<StructureRefusal> {
    let mut others = positions.iter().filter(|other| Some(other.id) != id);
    if others.clone().any(|other| same_name(&other.code, &details.code)) {
        return Some(StructureRefusal::CodeTaken);
    }
    if others.any(|other| !other.archived && same_name(&other.title, &details.title)) {
        return Some(StructureRefusal::NameTaken);
    }
    let known = |wanted| departments.iter().any(|one| one.id == wanted && !one.archived);

    details
        .department_id
        .is_some_and(|wanted| !known(wanted))
        .then_some(StructureRefusal::DepartmentUnknown)
}

/// What still stands on a department: nothing may be left behind by it.
pub fn department_in_use(
    departments: &[Department],
    positions: &[Position],
    people: &[Person],
    department: &Department,
) -> Option<StructureRefusal> {
    if departments
        .iter()
        .any(|one| !one.archived && one.parent_id == Some(department.id))
    {
        return Some(StructureRefusal::HasDepartments);
    }
    if positions
        .iter()
        .any(|one| !one.archived && one.department_id == Some(department.id))
    {
        return Some(StructureRefusal::HasPositions);
    }

    holders(people, &department.name, |person| person.department.as_deref())
        .next()
        .map(|_| StructureRefusal::HasPeople)
}

/// Those still here whose record names this.
pub fn holders<'a>(
    people: &'a [Person],
    name: &'a str,
    named: impl Fn(&Person) -> Option<&str> + 'a,
) -> impl Iterator<Item = &'a Person> {
    people
        .iter()
        .filter(move |person| !person.has_left && named(person).is_some_and(|value| same_name(value, name)))
}
