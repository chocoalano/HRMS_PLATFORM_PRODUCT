import type { Progress } from '@/domains/approvals';

export type RequisitionStatus =
    | 'draft'
    | 'pending'
    | 'approved'
    | 'open'
    | 'on_hold'
    | 'filled'
    | 'closed'
    | 'cancelled'
    | 'rejected';

export type HiringReason = 'new_position' | 'replacement' | 'expansion' | 'other';

export type Department = { id: number; name: string };

export type Requisition = {
    id: number;
    number: string;
    title: string;
    department_id: number | null;
    department: string | null;
    position_title: string;
    headcount: number;
    hired_count: number;
    reason: HiringReason;
    reason_note: string;
    /** Gross rupiah a month for one person. */
    salary_min: number;
    salary_max: number;
    target_date: string;
    status: RequisitionStatus;
    requester: string;
    /** Whether the person looking asked for it. */
    mine: boolean;
    progress: Progress | null;
    decision_note: string | null;
    decided_at: string | null;
    opened_at: string | null;
    closed_at: string | null;
    close_reason: string | null;
    created_at: string;
};

/** What the person looking may do with one requisition as it stands. */
export type Allowed = {
    edit: boolean;
    submit: boolean;
    cancel: boolean;
    open: boolean;
    hold: boolean;
    resume: boolean;
    close: boolean;
    headcount: boolean;
    /** The turn they may answer now, when it is theirs. */
    decide: number | null;
    /** There is a pipeline to open, and they recruit. */
    pipeline: boolean;
    /** Publications may be written down. */
    post: boolean;
    /** Applications still run although the requisition is finished. */
    end_remaining: boolean;
};

/** Where a requisition was published. Nothing was sent there by this application. */
export type ChannelPost = { id: number; channel: string; link: string | null; posted_on: string };

/** The form's fields, all as the person types them. */
export type Draft = {
    title: string;
    department_id: string;
    position_title: string;
    headcount: string;
    reason: string;
    reason_note: string;
    salary_min: string;
    salary_max: string;
    target_date: string;
};
