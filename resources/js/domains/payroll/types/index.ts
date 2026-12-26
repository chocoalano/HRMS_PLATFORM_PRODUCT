export type PayRow = {
    employee_id: number;
    name: string;
    number: string;
    grade: string | null;
    working_days: number;
    paid_days: number;
    unpaid_days: number;
    base_pay: number;
    unpaid_deduction: number;
    overtime_hours: number;
    overtime_pay: number;
    total: number;
};

/** What someone is paid today, or from the next date recorded; all empty when nothing is. */
export type SalaryLine = {
    employee_id: number;
    name: string;
    number: string;
    effective_from: string | null;
    basic: number | null;
    fixed_allowance: number | null;
    variable_allowance: number | null;
    grade: string | null;
};

export type CutoffState = 'open' | 'preview' | 'locked' | 'exported' | 'acknowledged';
export type Component =
    | 'base_pay'
    | 'unpaid_leave'
    | 'overtime'
    | 'reimbursement'
    | 'cash_advance'
    | 'ewa'
    | 'bpjs'
    | 'pph21'
    | 'thr'
    | 'employer_contribution'
    | 'tax_borne'
    | 'tax_allowance'
    | 'pph21_surcharge'
    | 'pph26'
    | 'loan_benefit';

export type Line = {
    component: Component;
    amount: number;
    taxable: boolean;
    source_type: string;
    source_id: number | null;
    detail: string;
    /** What the employer pays alongside, for a line that does not move the pay. */
    memo: number;
    /** The rate rows and figures the amount was worked out from. */
    basis: Record<string, unknown> | null;
};

/** One person's lines in a period, and what they come to. */
export type EmployeeLines = {
    employee_id: number;
    number: string;
    name: string;
    net: number;
    lines: Line[];
};

export type PeriodException = {
    id: number;
    kind: 'deduction_failed' | 'ewa_deduction_failed' | 'export_mismatch' | 'delivery_failed';
    employee: string | null;
    amount: number;
    open: boolean;
    note: string | null;
};

export type Readiness = { blockers: string[]; warnings: string[] };

export type Cutoff = {
    state: CutoffState;
    version: number;
    prepared_at: string | null;
    locked_at: string | null;
    reopen_reason: string | null;
    total: number;
    /** The snapshot holds BPJS, PPh 21, and THR. */
    statutory: boolean;
};

export type HandedOver = {
    idempotency_key: string;
    contract: string;
    checksum: string;
    acknowledged_ref: string | null;
    acknowledged_total: number | null;
};

export type PeriodLink = {
    period: string;
    state: CutoffState;
    version: number;
};

export type PeriodFigures = {
    period: string;
    state: CutoffState;
    version: number;
    reopened: number;
    employees: number;
    total: number;
    unpaid_leave: number;
    overtime: number;
    reimbursement: number;
    cash_advance: number;
    /** What was taken back for wages drawn early. Negative, as in the snapshot. */
    ewa: number;
    open_exceptions: number;
};

export type AgingBucket = { label: string; count: number; amount: number };
export type CategoryUse = {
    name: string;
    per_year: number | null;
    used: number;
};

/** One period of someone's own breakdown. */
export type Breakdown = {
    period: string;
    from: string;
    to: string;
    state: CutoffState;
    net: number;
    /** The period carries BPJS, PPh 21, and THR, so what the person reads is a payslip. */
    payslip: boolean;
    employee_name: string;
    employee_number: string;
    lines: Line[];
};

/** One person's year of PPh 21, without the numbers they are taxed by. */
export type WithholdingRow = {
    number: string;
    name: string;
    status: string | null;
    has_tax_id: boolean;
    settled: boolean;
    gross: number | null;
    position_cost: number | null;
    pension: number | null;
    net: number | null;
    ptkp: number | null;
    taxable: number | null;
    owed: number | null;
    withheld: number | null;
};

/** How the hand-over was sent to the accounting system. Taken by the receiver is not acknowledged by Finance. */
export type DeliveryState = {
    status: 'pending' | 'accepted' | 'failed' | 'cancelled' | 'discarded';
    attempts: number;
    resends: number;
    last_status: number | null;
    last_error: string | null;
    last_attempt_at: string | null;
    accepted_at: string | null;
};

export type OpenException = {
    kind: PeriodException['kind'];
    amount: number;
    days: number;
};

export type ReconciliationRow = {
    period: string;
    state: CutoffState;
    version: number;
    exported: boolean;
    snapshot_total: number | null;
    acknowledged_total: number | null;
    acknowledged_ref: string | null;
    difference: number | null;
    open: OpenException[];
    oldest_days: number | null;
    delivery: DeliveryState | null;
};

/** A hand-over that was never sent to the accounting system. */
export type UnsentDelivery = { period: string; version: number; total: number };

export type Reconciliation = {
    unsent: UnsentDelivery[];
    endpoint: 'missing' | 'inactive' | 'active';
    rows: ReconciliationRow[];
    open_mismatches: number;
    open_failed_deliveries: number;
    open_difference: number;
};
