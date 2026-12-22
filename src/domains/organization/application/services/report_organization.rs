//! What HR and managers read off the structure on one day. People are as they are now; who reports
//! to whom is as it stood on the day.

use laravel::time::civil::Date;

use super::manage_structure;
use crate::domains::organization::application::ports::{People, Ports};
use crate::domains::organization::domain::repositories::ReportingRepository;
use crate::domains::organization::domain::{
    Approval, Delegation, LineKind, Person, Position, ReportingLine, Route, RouteProblem, holders, manager_on, route,
    same_name,
};
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::branch_access;

/// Someone still here and who they report to.
pub struct Placed {
    pub person: Person,
    pub manager_id: Option<u64>,
    /// Dotted lines: the line and who it runs to.
    pub matrix: Vec<(u64, u64)>,
}

pub struct Chart {
    pub people: Vec<Placed>,
    /// Those still to start: not on the chart yet, though their line can be set before the day.
    pub joining: Vec<Person>,
    pub pending: Vec<ReportingLine>,
    pub delegations: Vec<Delegation>,
}

pub struct Reports {
    pub people: Vec<Person>,
    /// The positions in use, each with how many hold it.
    pub positions: Vec<(Position, usize)>,
    /// Each manager with how many report to them directly.
    pub spans: Vec<(u64, usize)>,
    pub matrix: Vec<(u64, u64)>,
    /// Those whose approvals would not get where they should.
    pub exceptions: Vec<(u64, Vec<RouteProblem>)>,
    /// Those the company's departments and positions do not cover.
    pub outside: Vec<u64>,
    /// Whether any line holds that day. Without one there is nothing to find fault with.
    pub has_lines: bool,
    /// The route of the person asked about.
    pub route: Option<(u64, Route)>,
}

pub struct Member {
    pub person: Person,
    pub kind: LineKind,
    pub route: Route,
}

/// What a manager sees: themselves, those reporting to them, and their delegations.
pub struct Team {
    pub me: Option<Person>,
    pub members: Vec<Member>,
    /// Those with an account, whom an approval can be handed to.
    pub colleagues: Vec<Person>,
    pub delegations: Vec<Delegation>,
}

pub async fn chart(ports: &impl Ports, scope: TenantScope, day: Date) -> laravel::Result<Chart> {
    let lines = ports.reporting().lines(scope).await?;
    let mut people = ports.people().all(scope).await?;
    people.retain(|person| (person.here() || person.incoming) && branch_access::sees(person.id));
    let (joining, people): (Vec<Person>, Vec<Person>) = people.into_iter().partition(|person| person.incoming);
    let placed = people
        .into_iter()
        .map(|person| Placed {
            manager_id: manager_on(&lines, person.id, day),
            matrix: dotted(&lines, person.id, day),
            person,
        })
        .collect();
    let delegations = ports.reporting().delegations(scope).await?;

    Ok(Chart {
        people: placed,
        joining,
        pending: lines
            .into_iter()
            .filter(|line| line.approval == Approval::Pending && branch_access::sees(line.employee_id))
            .collect(),
        delegations: delegations
            .into_iter()
            .filter(|one| !one.revoked && one.ends_on >= day && branch_access::sees(one.manager_id))
            .collect(),
    })
}

pub async fn reports(
    ports: &impl Ports,
    scope: TenantScope,
    day: Date,
    about: Option<u64>,
) -> laravel::Result<Reports> {
    let lines = ports.reporting().lines(scope).await?;
    let delegations = ports.reporting().delegations(scope).await?;
    let people = present(ports, scope).await?;
    let departments = manage_structure::departments(ports, scope).await?;
    let positions = manage_structure::positions(ports, scope).await?;
    let has_lines = lines.iter().any(|line| line.holds_on(day) && line.manager_id.is_some());

    let mut spans: Vec<(u64, usize)> = people
        .iter()
        .map(|manager| {
            let direct = people
                .iter()
                .filter(|person| manager_on(&lines, person.id, day) == Some(manager.id))
                .count();
            (manager.id, direct)
        })
        .filter(|(_, direct)| *direct > 0)
        .collect();
    spans.sort_by_key(|(_, direct)| std::cmp::Reverse(*direct));

    let matrix: Vec<(u64, u64)> = people
        .iter()
        .flat_map(|person| {
            dotted(&lines, person.id, day)
                .into_iter()
                .map(|(_, manager)| (person.id, manager))
        })
        .collect();

    let exceptions: Vec<(u64, Vec<RouteProblem>)> = if has_lines {
        people
            .iter()
            .map(|person| {
                let found = route(&lines, &delegations, &people, person.id, day);
                (person.id, found.problems)
            })
            .filter(|(_, problems)| !problems.is_empty())
            .collect()
    } else {
        Vec::new()
    };

    // A company that keeps no departments, say, is not missing one from anybody.
    let outside: Vec<u64> = people
        .iter()
        .filter(|person| {
            let unknown = |value: &Option<String>, mut names: Vec<&str>| {
                !names.is_empty()
                    && value.as_deref().is_none_or(|value| {
                        names.retain(|name| same_name(name, value));
                        names.is_empty()
                    })
            };
            unknown(
                &person.department,
                departments.iter().map(|one| one.name.as_str()).collect(),
            ) || unknown(
                &person.position,
                positions.iter().map(|one| one.title.as_str()).collect(),
            )
        })
        .map(|person| person.id)
        .collect();

    let in_sight: Vec<Person> = people
        .iter()
        .filter(|person| branch_access::sees(person.id))
        .cloned()
        .collect();
    let positions = positions
        .into_iter()
        .map(|position| {
            let held = holders(&in_sight, &position.title, |person| person.position.as_deref()).count();
            (position, held)
        })
        .collect();

    let route = about
        .filter(|id| branch_access::sees(*id) && people.iter().any(|person| person.id == *id))
        .map(|id| (id, route(&lines, &delegations, &people, id, day)));
    let mut people = people;
    people.retain(|person| branch_access::sees(person.id));
    spans.retain(|(manager, _)| branch_access::sees(*manager));
    let matrix: Vec<(u64, u64)> = matrix
        .into_iter()
        .filter(|(person, manager): &(u64, u64)| branch_access::sees(*person) && branch_access::sees(*manager))
        .collect();
    let exceptions: Vec<(u64, Vec<RouteProblem>)> = exceptions
        .into_iter()
        .filter(|(person, _)| branch_access::sees(*person))
        .collect();
    let outside: Vec<u64> = outside.into_iter().filter(|id| branch_access::sees(*id)).collect();

    Ok(Reports {
        people,
        positions,
        spans,
        matrix,
        exceptions,
        outside,
        has_lines,
        route,
    })
}

/// The team of whoever signs in with the account, as of the day.
pub async fn team(ports: &impl Ports, scope: TenantScope, user_id: u64, day: Date) -> laravel::Result<Team> {
    let people = present(ports, scope).await?;
    let Some(me) = people.iter().find(|person| person.user_id == Some(user_id)).cloned() else {
        return Ok(Team {
            me: None,
            members: Vec::new(),
            colleagues: Vec::new(),
            delegations: Vec::new(),
        });
    };

    let lines = ports.reporting().lines(scope).await?;
    let delegations = ports.reporting().delegations(scope).await?;
    let members = people
        .iter()
        .filter_map(|person| {
            let kind = if manager_on(&lines, person.id, day) == Some(me.id) {
                LineKind::Primary
            } else if dotted(&lines, person.id, day)
                .iter()
                .any(|(_, manager)| *manager == me.id)
            {
                LineKind::Matrix
            } else {
                return None;
            };
            if !branch_access::sees(person.id) {
                return None;
            }
            Some(Member {
                person: person.clone(),
                kind,
                route: route(&lines, &delegations, &people, person.id, day),
            })
        })
        .collect();
    let colleagues = people
        .iter()
        .filter(|person| person.user_id.is_some() && person.id != me.id && branch_access::sees(person.id))
        .cloned()
        .collect();
    let delegations = delegations
        .into_iter()
        .filter(|one| one.manager_id == me.id && !one.revoked && one.ends_on >= day)
        .collect();

    Ok(Team {
        me: Some(me),
        members,
        colleagues,
        delegations,
    })
}

/// Those still working here, in the order the port gives them.
async fn present(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Person>> {
    let mut people = ports.people().all(scope).await?;
    people.retain(Person::here);

    Ok(people)
}

fn dotted(lines: &[ReportingLine], employee_id: u64, day: Date) -> Vec<(u64, u64)> {
    lines
        .iter()
        .filter(|line| line.employee_id == employee_id && line.kind == LineKind::Matrix && line.holds_on(day))
        .filter_map(|line| line.manager_id.map(|manager| (line.id, manager)))
        .collect()
}
