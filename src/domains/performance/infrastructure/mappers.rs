//! Between rows and the domain.

use laravel::crypt::Encrypted;

use super::records::{
    PerformanceActionItem, PerformanceAnonymousResponse, PerformanceCalibration, PerformanceCheckin,
    PerformanceCommitteeMember, PerformanceCompetency, PerformanceCycle, PerformanceCycleCompetency,
    PerformanceFeedback, PerformanceGoal, PerformanceMeasure, PerformanceMeeting, PerformanceParticipant,
    PerformancePeerProposal, PerformancePlanReview, PerformanceResult, PerformanceReviewAssignment,
};
use crate::domains::performance::domain::{
    ActionItem, Answers, Assignment, Calibration, Checkin, CommitteeMember, Competency, CompetencyDetails, Cycle,
    CycleCompetency, CycleDetails, Decimal, Evidence, Feedback, Goal, Measure, Meeting, MeetingContent, Participant,
    ParticipantScope, PeerProposal, PlanReview, PlanState, Response, ResultRecord,
};

fn count(number: i32) -> u32 {
    u32::try_from(number).unwrap_or(0)
}

impl From<PerformanceCycle> for Cycle {
    fn from(row: PerformanceCycle) -> Self {
        let names = row.scope_names.0;
        let scope = match row.scope_kind.as_str() {
            "departments" => ParticipantScope::Departments(names),
            "branches" => ParticipantScope::Branches(names),
            _ => ParticipantScope::All,
        };

        Self {
            id: row.id,
            details: CycleDetails {
                name: row.name,
                starts_on: row.starts_on,
                ends_on: row.ends_on,
                join_until: row.join_until,
                scope,
                cadence: row.cadence,
                settings: row.settings.0,
            },
            status: row.status,
            opened_on: row.opened_on,
            started_on: row.started_on,
            review_opened_on: row.review_opened_on,
            created_at: row.created_at,
        }
    }
}

impl From<PerformanceParticipant> for Participant {
    fn from(row: PerformanceParticipant) -> Self {
        Self {
            id: row.id,
            cycle_id: row.cycle_id,
            employee_id: row.employee_id,
            manager_employee_id: row.manager_employee_id,
            department: row.department,
            position: row.position,
            branch: row.branch,
            plan: PlanState {
                status: row.plan_status,
                version: count(row.plan_version),
                note: row.plan_note.map(|sealed| sealed.into_inner()),
                submitted_on: row.submitted_on,
                decided_on: row.decided_on,
                decided_by_sub: row.decided_by_sub,
            },
            potential: row.potential,
            potential_by_sub: row.potential_by_sub,
            asked_at_opening: row.asked_at_opening,
        }
    }
}

impl From<PerformanceCompetency> for Competency {
    fn from(row: PerformanceCompetency) -> Self {
        Self {
            id: row.id,
            details: CompetencyDetails {
                name: row.name,
                description: row.description,
                levels: row.levels.0,
            },
            archived: row.archived_at.is_some(),
        }
    }
}

impl From<PerformanceCycleCompetency> for CycleCompetency {
    fn from(row: PerformanceCycleCompetency) -> Self {
        Self {
            competency_id: row.competency_id,
            target: row.target,
            target_name: row.target_name,
            name: row.name,
            description: row.description,
            levels: row.levels.0,
        }
    }
}

impl From<PerformanceMeasure> for Measure {
    fn from(row: PerformanceMeasure) -> Self {
        Self {
            id: row.id,
            title: row.title,
            direction: row.direction,
            target: Decimal::from_raw(row.target),
            unit: row.unit,
            actual: row.actual.map(Decimal::from_raw),
            actual_on: row.actual_on,
        }
    }
}

/// A goal with its measures, in their order.
pub fn goal(row: PerformanceGoal, measures: Vec<Measure>) -> Goal {
    Goal {
        id: row.id,
        cycle_id: row.cycle_id,
        level: row.level,
        department: row.department,
        employee_id: row.employee_id,
        parent_id: row.parent_id,
        kind: row.kind,
        title: row.title,
        description: row.description,
        weight: count(row.weight),
        measures,
    }
}

impl From<PerformancePlanReview> for PlanReview {
    fn from(row: PerformancePlanReview) -> Self {
        Self {
            action: row.action,
            version: count(row.version),
            note: row.note.map(|sealed| sealed.into_inner()),
            actor_sub: row.actor_sub,
            actor_employee_id: row.actor_employee_id,
            snapshot: row.snapshot.0,
            at: row.created_at,
        }
    }
}

impl From<PerformanceCheckin> for Checkin {
    fn from(row: PerformanceCheckin) -> Self {
        let evidence = match (
            row.evidence_path,
            row.evidence_name,
            row.evidence_mime,
            row.evidence_sha256,
        ) {
            (Some(path), Some(name), Some(mime), Some(sha256)) => Some(Evidence {
                path,
                name,
                mime,
                sha256,
            }),
            _ => None,
        };

        Self {
            id: row.id,
            cycle_id: row.cycle_id,
            goal_id: row.goal_id,
            author_sub: row.author_sub,
            author_employee_id: row.author_employee_id,
            checked_on: row.checked_on,
            note: row.note.map(|sealed| sealed.into_inner()).unwrap_or_default(),
            values: row.recorded.0,
            evidence,
            created_at: row.created_at,
        }
    }
}

impl From<PerformancePeerProposal> for PeerProposal {
    fn from(row: PerformancePeerProposal) -> Self {
        Self {
            id: row.id,
            cycle_id: row.cycle_id,
            subject_employee_id: row.subject_employee_id,
            peer_employee_id: row.peer_employee_id,
            status: row.status,
        }
    }
}

impl TryFrom<PerformanceReviewAssignment> for Assignment {
    type Error = laravel::Error;

    fn try_from(row: PerformanceReviewAssignment) -> laravel::Result<Self> {
        let answers: Option<Answers> = row
            .answers
            .map(|sealed| serde_json::from_str(&sealed.into_inner()))
            .transpose()?;

        Ok(Self {
            id: row.id,
            cycle_id: row.cycle_id,
            subject_employee_id: row.subject_employee_id,
            reviewer_employee_id: row.reviewer_employee_id,
            relation: row.relation,
            submitted: row.submitted,
            answers,
            drafted_by: row.drafted_by_sub,
        })
    }
}

impl TryFrom<PerformanceAnonymousResponse> for Response {
    type Error = laravel::Error;

    fn try_from(row: PerformanceAnonymousResponse) -> laravel::Result<Self> {
        Ok(Self {
            relation: row.relation,
            answers: serde_json::from_str(&row.answers.into_inner())?,
        })
    }
}

/// What an empty column means.
fn opened(sealed: Option<Encrypted<String>>) -> String {
    sealed.map(Encrypted::into_inner).unwrap_or_default()
}

impl From<PerformanceMeeting> for Meeting {
    fn from(row: PerformanceMeeting) -> Self {
        Self {
            id: row.id,
            manager_employee_id: row.manager_employee_id,
            report_employee_id: row.report_employee_id,
            manager_sub: row.manager_sub,
            report_sub: row.report_sub,
            content: MeetingContent {
                scheduled_on: row.scheduled_on,
                scheduled_time: row.scheduled_time,
                agenda: opened(row.agenda),
                shared_notes: opened(row.shared_notes),
            },
            status: row.status,
            revision: u32::try_from(row.revision).unwrap_or_default(),
        }
    }
}

impl From<PerformanceActionItem> for ActionItem {
    fn from(row: PerformanceActionItem) -> Self {
        Self {
            id: row.id,
            meeting_id: row.meeting_id,
            owner_employee_id: row.owner_employee_id,
            title: row.title.into_inner(),
            due_on: row.due_on,
            status: row.status,
            created_on: row.created_on,
            done_on: row.done_on,
        }
    }
}

impl From<PerformanceFeedback> for Feedback {
    fn from(row: PerformanceFeedback) -> Self {
        Self {
            id: row.id,
            author_employee_id: row.author_employee_id,
            author_sub: row.author_sub,
            recipient_employee_id: row.recipient_employee_id,
            recipient_sub: row.recipient_sub,
            visibility: row.visibility,
            body: row.body.into_inner(),
            given_on: row.given_on,
        }
    }
}

impl From<PerformanceCommitteeMember> for CommitteeMember {
    fn from(row: PerformanceCommitteeMember) -> Self {
        Self {
            cycle_id: row.cycle_id,
            employee_id: row.employee_id,
            member_sub: row.member_sub,
            departments: (!row.all_departments).then_some(row.departments.0),
        }
    }
}

impl TryFrom<PerformanceResult> for ResultRecord {
    type Error = laravel::Error;

    fn try_from(row: PerformanceResult) -> laravel::Result<Self> {
        let scored = |raw: Option<i64>| raw.map(Decimal::from_raw);

        Ok(Self {
            id: row.id,
            cycle_id: row.cycle_id,
            employee_id: row.employee_id,
            department: row.department,
            plan_version: count(row.plan_version),
            kpi: scored(row.kpi_score),
            competency: scored(row.competency_score),
            raw: scored(row.raw_score),
            potential: row.potential,
            calibrated_score: scored(row.calibrated_score),
            calibrated_potential: row.calibrated_potential,
            revision: count(row.revision),
            sheet: serde_json::from_str(&row.sheet.into_inner())?,
            box_number: row.box_number.and_then(|one| u8::try_from(one).ok()),
            published_on: row.published_on,
            acknowledged_on: row.acknowledged_on,
            response: row.response.map(|sealed| sealed.into_inner()),
        })
    }
}

impl From<PerformanceCalibration> for Calibration {
    fn from(row: PerformanceCalibration) -> Self {
        Self {
            by_employee_id: row.by_employee_id,
            score_before: row.score_before.map(Decimal::from_raw),
            score_after: row.score_after.map(Decimal::from_raw),
            potential_before: row.potential_before,
            potential_after: row.potential_after,
            reason: row.reason.into_inner(),
            made_on: row.made_on,
        }
    }
}
