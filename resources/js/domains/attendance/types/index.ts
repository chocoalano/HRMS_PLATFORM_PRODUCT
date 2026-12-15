export type Zone = 'wib' | 'wita' | 'wit';

export type Site = {
    id: number;
    name: string;
    branch_id: number | null;
    latitude: number;
    longitude: number;
    radius_m: number;
    zone: Zone;
};

export type PersonChoice = { id: number; number: string; name: string };

export type Assignment = {
    id: number;
    employee_id: number;
    employee: string;
    number: string;
    site_id: number;
    flexible: boolean;
    starts_on: string;
    ends_on: string | null;
};

export type BranchChoice = { id: number; label: string };

export type Shift = {
    id: number;
    code: string;
    name: string;
    starts: string;
    ends: string;
    break_minutes: number;
    tolerance_minutes: number;
    overnight: boolean;
};

export type RosterEntry = {
    id: number;
    employee_id: number;
    date: string;
    day_off: boolean;
    label: string;
};

export type SessionStatus =
    | 'off'
    | 'upcoming'
    | 'working'
    | 'present'
    | 'missing_out'
    | 'absent'
    | 'in_review'
    | 'on_leave'
    | 'holiday';

export type Session = {
    date: string;
    shift: string | null;
    day_off: boolean;
    clock_in: string | null;
    clock_out: string | null;
    status: SessionStatus;
    late_minutes: number;
    early_minutes: number;
    half_leave: 'first_half' | 'second_half' | null;
};

export type Place = { name: string; radius_m: number; flexible: boolean };

export type ShiftChoice = { id: number; date: string; label: string };

export type CorrectionStatus = 'pending' | 'approved' | 'rejected' | 'withdrawn';

export type Correction = {
    id: number;
    employee: string;
    date: string;
    shift: string | null;
    clock_in: string | null;
    clock_out: string | null;
    reason: string;
    evidence: string | null;
    status: CorrectionStatus;
    note: string | null;
};

export type FlaggedPunch = {
    id: number;
    employee: string;
    direction: 'in' | 'out';
    at: string;
    site: string;
    distance_m: number;
    outside: boolean;
    unscheduled: boolean;
    low_accuracy: boolean;
    mocked: boolean;
    reason: string | null;
    selfie: boolean;
    offline_sent: string | null;
};

export type ReportRow = Session & {
    employee_id: number;
    name: string;
    department: string | null;
    age_days: number;
    overdue: boolean;
};

export type Recap = {
    name: string;
    number: string;
    department: string | null;
    days_present: number;
    late_days: number;
    late_minutes: number;
    early_minutes: number;
    exceptions: number;
};

export type ReportFilters = { date: string; month: string; site: number | null; department: string | null };

export type Holiday = { id: number; day: string; name: string };

/** A shift someone could put up or ask for. */
export type ShiftOffer = { id: number; name: string; date: string; label: string };

export type SwapStatus = 'asked' | 'agreed' | 'approved' | 'declined' | 'rejected' | 'cancelled';

export type Swap = {
    id: number;
    status: SwapStatus;
    requester: string;
    colleague: string;
    requester_date: string;
    requester_shift: string | null;
    colleague_date: string;
    colleague_shift: string | null;
    reason: string;
    note: string | null;
    lapsed: boolean;
    can_answer: boolean;
    can_cancel: boolean;
};

export type Machine = { id: number; name: string; site_id: number; last_seen: string | null };

export type MachinePin = { employee_id: number; employee: string; pin: string };

/** How far the roster covers the team on one day. */
export type Coverage = { date: string; people: number; scheduled: number; off: number; unscheduled: number };

/** One branch's month, to set beside the others. */
export type BranchRecap = {
    branch: string;
    people: number;
    /** Shifts that have been and for which someone was expected. */
    due: number;
    present: number;
    late: number;
    late_minutes: number;
    absent: number;
    /** `present` as a percentage of `due`. */
    rate: number;
};
