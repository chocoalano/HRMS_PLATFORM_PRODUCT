import type { Progress } from '@/domains/approvals';

export type ClaimStatus = 'pending' | 'approved' | 'rejected' | 'cancelled' | 'paid';

export type Claim = {
    id: number;
    who: string;
    category: string;
    amount: number;
    expense_date: string;
    description: string;
    receipt: string | null;
    status: ClaimStatus;
    /** What an approver agreed to pay, once one has; `amount` is what was asked. */
    approved_amount: number | null;
    /** Why it is less than was asked. */
    approval_note: string | null;
    progress: Progress | null;
    /** A payroll period carries it and pays it when the period is acknowledged. */
    in_payroll: boolean;
    paid_ref: string | null;
};

export type Category = {
    id: number;
    name: string;
    per_claim: number | null;
    per_month: number | null;
    per_year: number | null;
    needs_receipt: boolean;
    taxable: boolean;
    min_service_months: number;
    archived: boolean;
};

/** What a reader made of a receipt, as the server flashes it. Every part may be missing. */
export type ReceiptReading = {
    status: 'read' | 'disabled' | 'failed' | 'nothing';
    merchant?: string | null;
    date?: string | null;
    total?: number | null;
    /** From 0 to 1. */
    confidence?: number | null;
};
