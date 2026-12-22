import type { Paginator } from '@/shared/types';
import type { CandidateRow } from './candidate';
import type { RequisitionStatus } from './requisition';

export type StageKind = 'active' | 'hired' | 'rejected';

export type ApplicationStatus = 'active' | 'hired' | 'rejected' | 'withdrawn';

export type HistoryEvent = 'added' | 'moved' | 'withdrawn' | 'reapplied' | 'merged';

export type Stage = { id: number; name: string; kind: StageKind };

export type PipelineRequisition = {
    id: number;
    number: string;
    title: string;
    position_title: string;
    headcount: number;
    status: RequisitionStatus;
};

/** One application on the board. `version` goes back with a move. */
export type Card = {
    id: number;
    candidate_id: number;
    name: string;
    stage_id: number;
    status: ApplicationStatus;
    version: number;
    /** Whole days since it last moved. */
    days: number;
    consent_covers: boolean;
    /** Their data was removed: there is no page of theirs to open. */
    removed: boolean;
};

export type Choice = { id: number; name: string };

/** What the requisition's status lets this person do. The server checks each again. */
export type PipelineAllowed = { add: boolean; forward: boolean; end: boolean; stages: boolean };

export type Criterion = { name: string; weight: number };

export type Score = Criterion & { score: number };

export type Panelist = { id: number; name: string; number: string; can_score: boolean };

export type Interview = {
    id: number;
    /** As the company reads it, with its time zone. */
    starts_at: string;
    ends: string;
    place: string;
    note: string;
    criteria: Criterion[];
    /** `scored` is told to recruiters only. */
    interviewers: { id: number; name: string; scored: boolean | null }[];
    cancelled: boolean;
    /** The person looking is one of its interviewers. */
    mine: boolean;
    can_score: boolean;
    can_cancel: boolean;
    can_move: boolean;
    /** The day and the start as a form writes them. */
    date: string;
    starts: string;
};

export type Scorecard = {
    id: number;
    interview_id: number;
    evaluator: string;
    scores: Score[];
    /** Out of 100. */
    total: number;
    note: string;
    submitted_at: string;
    mine: boolean;
};

export type HistoryEntry = {
    id: number;
    event: HistoryEvent;
    from: string | null;
    to: string;
    at: string;
    /** Told to recruiters only, as is the reason. */
    by: string | null;
    reason: string | null;
};

export type ApplicationDetail = {
    id: number;
    status: ApplicationStatus;
    stage_id: number;
    stage: string;
    version: number;
};

/** `id` is null for an evaluator, who has no access to the candidate's page. */
export type Applicant = {
    id: number | null;
    name: string;
    consent_covers: boolean;
    /** There is a CV without contacts to read. */
    shared_cv: boolean;
};

export type ApplicationAllowed = { recruit: boolean; forward: boolean; end: boolean; schedule: boolean };

export type MyInterview = {
    id: number;
    application_id: number;
    candidate: string;
    position_title: string;
    requisition_title: string;
    starts_at: string;
    ends: string;
    place: string;
    scored: boolean;
};

/** One application as a candidate's page and the talent pool list it. */
export type Applied = {
    id: number;
    requisition_id: number;
    number: string;
    title: string;
    position_title: string;
    stage: string;
    status: ApplicationStatus;
};

export type Opening = { id: number; number: string; title: string; position_title: string };

export type TalentPage = Paginator<CandidateRow & { applications: Applied[] }>;

export type InterviewDraft = {
    date: string;
    starts: string;
    ends: string;
    place: string;
    note: string;
    criteria: Criterion[];
    interviewers: number[];
};
