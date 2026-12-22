//! The pure rules of reviews: who is asked, what may be sent, which groups may be shown, and how a
//! score is made of them.

use laravel::time::civil::Date;

use crate::domains::organization::Person;
use crate::domains::performance::policies;
use crate::domains::performance::{
    Answers, CycleSettings, Decimal, Group, GroupScore, Rating, Relation, ReviewRefusal, ShownGroup,
};

const MIN: u32 = 3;

fn number(text: &str) -> Decimal {
    Decimal::parse(text).unwrap_or_else(|| panic!("not a number: {text}"))
}

/// A relation whose `responses` reviews all gave `score` on two competencies.
fn group(relation: Relation, responses: u32, score: u64) -> GroupScore {
    let weight = match relation {
        Relation::Manager => 50,
        Relation::Own => 10,
        Relation::Peer => 25,
        Relation::Subordinate => 15,
    };

    GroupScore {
        relation,
        weight,
        responses,
        points: u64::from(responses) * 2 * score,
        ratings: u64::from(responses) * 2,
    }
}

fn anonymous(peers: u32, subordinates: u32) -> Vec<(Group, u32, u32)> {
    policies::combine_groups(
        &[
            group(Relation::Peer, peers, 4),
            group(Relation::Subordinate, subordinates, 2),
        ],
        MIN,
    )
    .iter()
    .map(|one| (one.group, one.weight, one.responses))
    .collect()
}

#[test]
fn groups_below_the_threshold_are_merged_or_left_out() {
    assert_eq!(anonymous(0, 0), []);
    assert_eq!(anonymous(2, 0), [], "below the threshold, nothing to merge with");
    assert_eq!(anonymous(1, 1), [], "together still too few");
    assert_eq!(anonymous(0, 2), []);
    assert_eq!(anonymous(3, 0), [(Group::Peer, 25, 3)]);
    assert_eq!(anonymous(2, 2), [(Group::Colleagues, 40, 4)]);
    assert_eq!(anonymous(3, 3), [(Group::Peer, 25, 3), (Group::Subordinate, 15, 3)]);
    // One half big enough and the other not: only the pool is shown, never a half beside it.
    assert_eq!(anonymous(4, 2), [(Group::Colleagues, 40, 6)]);
    assert_eq!(anonymous(1, 3), [(Group::Colleagues, 40, 4)]);
    // Exactly at the threshold, then one of the three never answers.
    assert_eq!(anonymous(2, 0), []);
}

#[test]
fn the_pool_is_the_mean_of_every_score_in_it() {
    let shown = policies::combine_groups(&[group(Relation::Peer, 4, 4), group(Relation::Subordinate, 2, 1)], MIN);
    assert_eq!(
        shown,
        [ShownGroup {
            group: Group::Colleagues,
            weight: 40,
            responses: 6,
            score: Some(number("3")),
        }]
    );
}

/// Whatever the counts, nothing that is shown lets a hidden group be worked out: every relation
/// appears at most once, every figure of anonymous answers covers at least the threshold, and a pool
/// stands alone.
#[test]
fn no_pair_of_shown_figures_gives_away_a_hidden_group() {
    for peers in 0..=9 {
        for subordinates in 0..=9 {
            let shown = anonymous(peers, subordinates);
            let mut covered = Vec::new();
            for (kind, _, responses) in &shown {
                assert!(*responses >= MIN, "{peers}+{subordinates}: {shown:?}");
                covered.extend_from_slice(policies::relations_of(*kind));
            }
            let mut once = covered.clone();
            once.sort();
            once.dedup();
            assert_eq!(once.len(), covered.len(), "{peers}+{subordinates}: {shown:?}");
            if shown.iter().any(|(kind, _, _)| *kind == Group::Colleagues) {
                assert_eq!(shown.len(), 1, "{peers}+{subordinates}: {shown:?}");
            }
        }
    }
}

#[test]
fn a_persons_own_and_their_managers_answers_stand_by_name() {
    let shown = policies::combine_groups(&[group(Relation::Own, 1, 3), group(Relation::Manager, 1, 4)], MIN);
    assert_eq!(
        shown.iter().map(|one| one.group).collect::<Vec<_>>(),
        [Group::Own, Group::Manager]
    );
    assert_eq!(policies::combine_groups(&[group(Relation::Manager, 0, 4)], MIN), []);
}

#[test]
fn the_competency_score_leans_only_on_what_is_shown() {
    let shown = [(Group::Own, 10, number("3")), (Group::Manager, 50, number("4"))];
    // (50 x 4 + 10 x 3) / 60: the groups left out take their weight with them.
    assert_eq!(policies::competency_score(&shown), Some(number("3.8333")));
    assert_eq!(policies::competency_score(&shown[..1]), None, "their own word alone");
    assert_eq!(policies::competency_score(&[]), None);
}

#[test]
fn the_final_score_is_goals_and_competency_by_the_cycles_weights() {
    let settings = CycleSettings::default();
    let both = |kpi, competency| policies::final_score(kpi, competency, &settings);
    assert_eq!(both(Some(number("4")), Some(number("3"))), Some(number("3.7")));
    assert_eq!(both(None, Some(number("3"))), None, "no approved goals");
    assert_eq!(both(Some(number("4")), None), None, "nobody reviewed");

    let only_competency = CycleSettings {
        kpi_weight: 0,
        competency_weight: 100,
        ..CycleSettings::default()
    };
    assert_eq!(
        policies::final_score(None, Some(number("3")), &only_competency),
        Some(number("3"))
    );
}

fn rating(competency_id: u64, score: Option<u32>, comment: &str) -> Rating {
    Rating {
        competency_id,
        score,
        comment: comment.to_owned(),
    }
}

fn checked(ratings: Vec<Rating>, summary: &str, complete: bool) -> Result<(), ReviewRefusal> {
    let answers = Answers {
        ratings,
        summary: summary.to_owned(),
    };

    policies::validate_answers(&answers, &[1, 2], complete)
}

#[test]
fn a_draft_may_be_partial_and_what_is_sent_is_whole() {
    assert_eq!(checked(vec![rating(1, Some(5), "")], "", false), Ok(()));
    assert_eq!(
        checked(vec![rating(1, Some(5), "")], "", true),
        Err(ReviewRefusal::Incomplete)
    );
    assert_eq!(
        checked(vec![rating(1, Some(5), ""), rating(2, None, "?")], "", true),
        Err(ReviewRefusal::Incomplete)
    );
    assert_eq!(
        checked(vec![rating(1, Some(5), ""), rating(2, Some(1), "")], "", true),
        Ok(())
    );
    assert_eq!(
        checked(vec![rating(3, Some(1), "")], "", false),
        Err(ReviewRefusal::BadCompetency)
    );
    assert_eq!(
        checked(vec![rating(1, Some(1), ""), rating(1, Some(2), "")], "", false),
        Err(ReviewRefusal::BadCompetency)
    );
    for score in [0, 6] {
        assert_eq!(
            checked(vec![rating(1, Some(score), "")], "", false),
            Err(ReviewRefusal::BadScore)
        );
    }
    let long = "a".repeat(1001);
    assert_eq!(
        checked(vec![rating(1, None, &long)], "", false),
        Err(ReviewRefusal::LongComment)
    );
    assert_eq!(checked(vec![], &long, false), Err(ReviewRefusal::LongComment));
    // With nothing to score, there is at least a word to send.
    let nothing = Answers::default();
    assert_eq!(
        policies::validate_answers(&nothing, &[], true),
        Err(ReviewRefusal::Incomplete)
    );
    let tidied = policies::tidy_answers(Answers {
        ratings: vec![rating(1, None, "   "), rating(2, Some(3), " baik ")],
        summary: "  ok ".to_owned(),
    });
    assert_eq!(tidied.ratings, [rating(2, Some(3), "baik")]);
    assert_eq!(tidied.summary, "ok");
}

fn person(id: u64) -> Person {
    Person {
        id,
        number: format!("E-{id}"),
        name: format!("Orang {id}"),
        department: None,
        position: None,
        branch: None,
        branch_id: None,
        user_id: Some(id),
        has_left: false,
        incoming: false,
        suspended: false,
        joined_on: Some("2025-01-01".parse::<Date>().unwrap()),
        left_on: None,
        employment_type: None,
    }
}

#[test]
fn everyone_is_asked_in_one_relation_and_the_gone_or_not_yet_started_not_at_all() {
    let (subject, manager, report, peer) = (person(1), person(2), person(3), person(4));
    let left = Person {
        has_left: true,
        ..person(5)
    };
    let incoming = Person {
        incoming: true,
        ..person(6)
    };
    let without_account = Person {
        user_id: None,
        ..person(7)
    };
    let weights = CycleSettings::default().relation_weights;
    let asked = policies::raters(
        &subject,
        Some(&manager),
        &[&report, &left, &incoming],
        // Their manager, their report, themselves, the gone, and a colleague.
        &[&manager, &report, &subject, &left, &incoming, &without_account, &peer],
        &weights,
    );
    assert_eq!(
        asked,
        [
            (1, Relation::Own),
            (2, Relation::Manager),
            (3, Relation::Subordinate),
            (4, Relation::Peer),
        ]
    );
    let gone = Person {
        has_left: true,
        ..subject.clone()
    };
    assert_eq!(
        policies::raters(&gone, Some(&manager), &[&report], &[&peer], &weights),
        []
    );

    let mut none_for_peers = weights;
    none_for_peers.peer = 0;
    none_for_peers.subordinate = 0;
    none_for_peers.manager = 90;
    assert_eq!(
        policies::raters(&subject, Some(&manager), &[&report], &[&peer], &none_for_peers),
        [(1, Relation::Own), (2, Relation::Manager)]
    );
}
