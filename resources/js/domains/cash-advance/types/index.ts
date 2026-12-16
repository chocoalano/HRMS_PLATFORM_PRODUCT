import type { Progress } from '@/domains/approvals';

export type AdvanceStatus = 'pending' | 'approved' | 'rejected' | 'cancelled' | 'active' | 'settled';

export type InstallmentStatus = 'scheduled' | 'deducted' | 'failed' | 'waived' | 'settled';

export type Installment = {
    id: number;
    number: number;
    /** `YYYY-MM`: the payroll month that takes it. */
    period: string;
    /** What the pay is asked for: `principal` and `interest` together. */
    amount: number;
    principal: number;
    interest: number;
    status: InstallmentStatus;
    note: string | null;
    /** A payroll period carries it. */
    in_payroll: boolean;
};

export type Advance = {
    id: number;
    who: string;
    principal: number;
    tenor: number;
    /** The yearly rate it was paid out at, in basis points, and what that comes to in all. */
    interest_bps: number;
    interest_total: number;
    reason: string;
    status: AdvanceStatus;
    progress: Progress | null;
    disbursed_on: string | null;
    disbursed_ref: string | null;
    /** What has been taken back. */
    taken: number;
    /** What is still owed. */
    remaining: number;
    /** What paying it off today takes, and the interest of what is to come that it spares. */
    payoff: number | null;
    interest_spared: number | null;
    installments: Installment[];
};

export type Policy = {
    ceiling_months: number;
    max_tenor: number;
    max_open: number;
    min_service_months: number;
    deduction_percent: number;
    /** The flat yearly interest in basis points (100 is 1%) and the most it may be set to. */
    interest_bps_per_year: number;
    max_interest_bps: number;
};
