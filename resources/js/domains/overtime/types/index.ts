import type { Progress } from '@/domains/approvals';

export type OvertimeLine = {
    id: number;
    who: string;
    work_date: string;
    starts: string;
    ends: string;
    minutes: number;
    reason: string;
    status: 'pending' | 'approved' | 'rejected' | 'cancelled';
    progress: Progress | null;
    day: 'workday' | 'rest_five' | 'rest_six' | 'short_holiday' | null;
    paid_minutes: number | null;
    multiplied_hours: number | null;
    flag: 'no_clock_out' | 'no_attendance' | null;
};

export type OvertimeSummary = {
    people: { name: string; department: string; minutes: number; multiplied_hours: number }[];
    departments: { department: string; minutes: number; multiplied_hours: number }[];
    /** Work past a shift that nobody asked to be paid for. */
    unasked: { name: string; date: string; minutes: number }[];
};
