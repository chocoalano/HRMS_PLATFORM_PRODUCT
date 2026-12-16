export type Subject = 'leave' | 'overtime' | 'reimbursement' | 'cash_advance' | 'requisition' | 'offer';

/** One thing about a request as it stood when asked; `ok` is false where it deserves a look. */
export type Check = { label: string; value: string; ok: boolean };

/** One turn: who answered, or who is to. */
export type Said = { level: number; who: string; approved: boolean | null; at: string | null; note: string | null };

/** A request waiting for this person's answer. */
export type Waiting = {
    id: number;
    subject: Subject;
    who: string;
    title: string;
    detail: string;
    level: number;
    levels: number;
    asked_at: string;
    /** When this turn is late; `null` without a limit. */
    due_at: string | null;
    overdue: boolean;
    evidence_url: string | null;
    checks: Check[];
    /** The most an answer may agree to, when the approver may agree to less than was asked. */
    adjustable: number | null;
    /** 0 while the tenant has saved no rule. */
    rule_version: number;
    history: Said[];
    decide_url: string;
};

/** What becomes of a turn nobody answers in time. */
export type OnOverdue = 'escalate' | 'approve';

/** How one kind of request is answered. `version` is 0 while nothing was saved. */
export type Rule = {
    subject: Subject;
    levels: number;
    /** Asked after the managers. */
    department_head: boolean;
    hr: boolean;
    finance: boolean;
    hours: number | null;
    on_overdue: OnOverdue;
    version: number;
};

/** A queue other than leave and overtime, decided outside this inbox. */
export type Queue = 'correction' | 'swap' | 'profile_change' | 'employment' | 'reporting_line';

/** How long such a queue may wait; `null` without a limit. */
export type Limit = { queue: Queue; hours: number | null };

/** How far a request is, as whoever asked sees it. */
export type Progress = {
    state: 'pending' | 'approved' | 'rejected' | 'cancelled';
    level: number | null;
    levels: number;
    with_hr: boolean;
    with_finance: boolean;
    note: string | null;
    due_at: string | null;
};

export type ApprovalReport = {
    pending: number;
    /** Waiting under a day, under three, under seven, and longer. */
    ages: number[];
    /** `approver` is `null` for HR. */
    queues: { approver: string | null; waiting: number; overdue: number; oldest_days: number }[];
    unowned: { title: string; who: string; asked_at: string }[];
    delegated: { title: string; who: string; approver: string; standing_in_for: string }[];
    rejections: { title: string; who: string; note: string | null; at: string | null }[];
    speed: { subject: Subject; version: number; decided: number; average_hours: number }[];
};
