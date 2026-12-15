import type { Progress } from '@/domains/approvals';

/** How a type's days reach a balance. */
export type Accrual = 'manual' | 'yearly' | 'monthly';

export type LeaveType = {
    id: number;
    name: string;
    paid: boolean;
    has_balance: boolean;
    half_day: boolean;
    max_days: number | null;
    default_days: number;
    accrual: Accrual;
    carry_max: number | null;
    carry_expiry_month: number | null;
    min_service_months: number;
    needs_attachment: boolean;
    employment_types: string[];
};

export type Balance = {
    leave_type_id: number;
    name: string;
    balance: number;
    pending: number;
    available: number;
    /** Carried days that will be lost if not used by the date. */
    expiring: { days: number; on: string } | null;
};

/** Which half of its only day a half-day request is for. */
export type Portion = 'first_half' | 'second_half';

export type LeaveStatus = 'pending' | 'approved' | 'rejected' | 'cancelled';

export type LeaveRequest = {
    id: number;
    leave_type_id: number;
    type_name: string;
    starts_on: string;
    ends_on: string;
    days: number;
    portion: Portion | null;
    reason: string;
    status: LeaveStatus;
    attachment: string | null;
    progress: Progress | null;
};

export type BookRequest = {
    id: number;
    who: string;
    type_name: string;
    starts_on: string;
    ends_on: string;
    days: number;
    portion: Portion | null;
    reason: string;
    status: LeaveStatus;
};

/** A day the whole company takes off, as HR keeps it. */
export type CollectiveDay = {
    id: number;
    day: string;
    name: string;
    leave_type_id: number | null;
    /** How many work it anyway. */
    working: number;
};

/** The same day, as one person is told of it. */
export type MyCollectiveDay = { day: string; name: string; working: boolean };

export type CalendarDay = { date: string; off: boolean; holiday: string | null; collective: string | null };

export type CalendarAway = { date: string; label: string; portion: Portion | null; pending: boolean };

export type CalendarMember = {
    id: number;
    name: string;
    department: string | null;
    relation: 'self' | 'manager' | 'peer' | 'report' | 'other';
    away: CalendarAway[];
};

export type LeavePerson = {
    id: number;
    name: string;
    number: string;
    department: string | null;
    balances: [number, number][];
};

export type LeaveReport = {
    year: number;
    balances: { name: string; type: string; balance: number; expired: number }[];
    used: { type: string; days: number; requests: number }[];
    waiting: { name: string; type: string; starts_on: string; waited_days: number }[];
};
