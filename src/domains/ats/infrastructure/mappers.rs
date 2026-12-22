//! Rows to what the domain works with.

use super::records;
use crate::domains::ats::domain::{
    Application, Candidate, CandidateDetails, ChannelPost, Consent, ConsentTerm, Conversion, Cv, DataRequest, Details,
    Evidence, Interview, Offer, OfferTerms, Requisition, Scorecard, SourceCost, Stage, StageChange, Task, TaskEvidence,
    TemplateItem,
};

fn count(number: i32) -> u32 {
    u32::try_from(number).unwrap_or(0)
}

impl From<records::AtsRequisition> for Requisition {
    fn from(row: records::AtsRequisition) -> Self {
        Self {
            id: row.id,
            number: row.number,
            details: Details {
                title: row.title,
                department_id: row.department_id,
                position_title: row.position_title,
                headcount: count(row.headcount),
                reason: row.reason,
                reason_note: row.reason_note,
                salary_min: row.salary_min,
                salary_max: row.salary_max,
                target_date: row.target_date,
            },
            hired_count: count(row.hired_count),
            status: row.status,
            requested_by_sub: row.requested_by_sub,
            requested_by_employee_id: row.requested_by_employee_id,
            approval_request_id: row.approval_request_id,
            decided_by_sub: row.decided_by_sub,
            decided_at: row.decided_at,
            decision_note: row.decision_note,
            opened_at: row.opened_at,
            closed_at: row.closed_at,
            close_reason: row.close_reason,
            filled_while_held: row.filled_while_held,
            created_at: row.created_at,
        }
    }
}

impl From<records::AtsCandidate> for Candidate {
    fn from(row: records::AtsCandidate) -> Self {
        let cv = match (row.cv_path, row.cv_name, row.cv_mime, row.cv_sha256) {
            (Some(path), Some(name), Some(mime), Some(sha256)) => Some(Cv {
                path,
                name,
                mime,
                sha256,
            }),
            _ => None,
        };

        let shared_cv = match (
            row.shared_cv_path,
            row.shared_cv_name,
            row.shared_cv_mime,
            row.shared_cv_sha256,
        ) {
            (Some(path), Some(name), Some(mime), Some(sha256)) => Some(Cv {
                path,
                name,
                mime,
                sha256,
            }),
            _ => None,
        };

        Self {
            id: row.id,
            details: CandidateDetails {
                full_name: row.full_name,
                email: row.email.map(|sealed| sealed.into_inner()),
                phone: row.phone.map(|sealed| sealed.into_inner()),
                birth_date: row.birth_date,
                source: row.source,
                source_note: row.source_note,
            },
            cv,
            shared_cv,
            purged_on: row.purged_on,
            status: row.status,
            talent_pool: row.talent_pool,
            closed_on: row.closed_on,
            merged_into_id: row.merged_into_id,
            created_at: row.created_at,
        }
    }
}

impl From<records::AtsConsent> for Consent {
    fn from(row: records::AtsConsent) -> Self {
        let evidence = match (row.evidence_path, row.evidence_mime, row.evidence_sha256) {
            (Some(path), Some(mime), Some(sha256)) => Some(Evidence { path, mime, sha256 }),
            _ => None,
        };

        Self {
            id: row.id,
            candidate_id: row.candidate_id,
            text_version: row.text_version,
            method: row.method,
            term: ConsentTerm {
                obtained_on: row.obtained_on,
                expires_on: row.expires_on,
            },
            evidence,
            withdrawn: row.withdrawn_by_request_id.is_some(),
            recorded_by_sub: row.recorded_by_sub,
            created_at: row.created_at,
        }
    }
}

impl From<records::AtsStage> for Stage {
    fn from(row: records::AtsStage) -> Self {
        Self {
            id: row.id,
            requisition_id: row.requisition_id,
            name: row.name,
            position: count(row.position),
            kind: row.kind,
        }
    }
}

impl From<records::AtsApplication> for Application {
    fn from(row: records::AtsApplication) -> Self {
        Self {
            id: row.id,
            candidate_id: row.candidate_id,
            requisition_id: row.requisition_id,
            stage_id: row.stage_id,
            status: row.status,
            version: count(row.version),
            changed_at: row.changed_at,
            created_at: row.created_at,
        }
    }
}

impl From<records::AtsStageChange> for StageChange {
    fn from(row: records::AtsStageChange) -> Self {
        Self {
            id: row.id,
            application_id: row.application_id,
            event: row.event,
            from_stage_name: row.from_stage_name,
            to_stage_id: row.to_stage_id,
            to_stage_name: row.to_stage_name,
            by_sub: row.by_sub,
            reason: row.reason.map(|sealed| sealed.into_inner()),
            at: row.at,
        }
    }
}

/// An interview with the employees who interview at it.
pub fn interview(row: records::AtsInterview, interviewers: Vec<u64>) -> Interview {
    Interview {
        id: row.id,
        application_id: row.application_id,
        starts_at: row.starts_at,
        ends_at: row.ends_at,
        place: row.place,
        note: row.note,
        criteria: row.criteria.0,
        interviewers,
        cancelled_at: row.cancelled_at,
        revision: count(row.revision),
    }
}

impl From<records::AtsScorecard> for Scorecard {
    fn from(row: records::AtsScorecard) -> Self {
        Self {
            id: row.id,
            application_id: row.application_id,
            interview_id: row.interview_id,
            evaluator_employee_id: row.evaluator_employee_id,
            scores: row.scores.0,
            total: count(row.total),
            note: row.note.map(|sealed| sealed.into_inner()).unwrap_or_default(),
            submitted_at: row.submitted_at,
        }
    }
}

impl From<records::AtsOffer> for Offer {
    fn from(row: records::AtsOffer) -> Self {
        Self {
            id: row.id,
            application_id: row.application_id,
            version: count(row.version),
            status: row.status,
            terms: OfferTerms {
                job_title: row.job_title,
                salary: row.salary,
                start_date: row.start_date,
                expires_on: row.expires_on,
                template_id: row.template_id,
            },
            letter: row.letter.map(|sealed| sealed.into_inner()),
            provider: row.provider,
            provider_reference: row.provider_reference,
            approval_request_id: row.approval_request_id,
            response_reason: row.response_reason.map(|sealed| sealed.into_inner()),
            created_by_sub: row.created_by_sub,
            sent_by_sub: row.sent_by_sub,
            sent_at: row.sent_at,
            responded_at: row.responded_at,
            reminded_on: row.reminded_on,
            created_at: row.created_at,
        }
    }
}

impl From<records::AtsConversion> for Conversion {
    fn from(row: records::AtsConversion) -> Self {
        Self {
            id: row.id,
            application_id: row.application_id,
            candidate_id: row.candidate_id,
            requisition_id: row.requisition_id,
            employee_id: row.employee_id,
            mode: row.mode,
            start_date: row.start_date,
            converted_by_sub: row.converted_by_sub,
            created_at: row.created_at,
        }
    }
}

impl From<records::AtsOnboardingTemplateItem> for TemplateItem {
    fn from(row: records::AtsOnboardingTemplateItem) -> Self {
        Self {
            title: row.title,
            group: row.task_group,
            kind: row.kind,
            due_days: row.due_days,
            owner_employee_id: row.owner_employee_id,
            requires_evidence: row.requires_evidence,
            depends_on: row.depends_on.0,
        }
    }
}

impl From<records::AtsOnboardingTask> for Task {
    fn from(row: records::AtsOnboardingTask) -> Self {
        let evidence = match (
            row.evidence_path,
            row.evidence_name,
            row.evidence_mime,
            row.evidence_sha256,
        ) {
            (Some(path), Some(name), Some(mime), Some(sha256)) => Some(TaskEvidence {
                path,
                name,
                mime,
                sha256,
            }),
            _ => None,
        };

        Self {
            id: row.id,
            conversion_id: row.conversion_id,
            employee_id: row.employee_id,
            position: count(row.position),
            title: row.title,
            group: row.task_group,
            kind: row.kind,
            due_on: row.due_on,
            owner_employee_id: row.owner_employee_id,
            requires_evidence: row.requires_evidence,
            depends_on: row.depends_on.0,
            status: row.status,
            note: row.note.map(|sealed| sealed.into_inner()),
            amount: row.amount,
            evidence,
            done_by_sub: row.done_by_sub,
            done_at: row.done_at,
            reminded_on: row.reminded_on,
            escalated_on: row.escalated_on,
        }
    }
}

impl From<records::AtsDataRequest> for DataRequest {
    fn from(row: records::AtsDataRequest) -> Self {
        Self {
            id: row.id,
            candidate_id: row.candidate_id,
            kind: row.kind,
            method: row.method,
            received_on: row.received_on,
            recorded_by_sub: row.recorded_by_sub,
            cancelled_at: row.cancelled_at,
            fulfilled_at: row.fulfilled_at,
        }
    }
}

impl From<records::AtsChannelPost> for ChannelPost {
    fn from(row: records::AtsChannelPost) -> Self {
        Self {
            id: row.id,
            requisition_id: row.requisition_id,
            channel: row.channel,
            link: row.link,
            posted_on: row.posted_on,
            created_by_sub: row.created_by_sub,
        }
    }
}

impl From<records::AtsSourceCost> for SourceCost {
    fn from(row: records::AtsSourceCost) -> Self {
        Self {
            id: row.id,
            source: row.source,
            amount: row.amount,
            spent_on: row.spent_on,
            note: row.note,
            recorded_by_sub: row.recorded_by_sub,
        }
    }
}
