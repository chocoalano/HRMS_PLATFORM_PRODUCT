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
