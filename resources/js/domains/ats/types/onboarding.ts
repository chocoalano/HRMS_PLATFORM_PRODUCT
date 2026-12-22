export type ConversionSubject = {
    application_id: number;
    candidate_name: string;
    has_cv: boolean;
    requisition_id: number;
    requisition_number: string;
    requisition_title: string;
};

/** What the candidate, the requisition and the accepted offer already say. */
export type ConversionSuggestion = {
    full_name: string;
    email: string | null;
    phone: string | null;
    birth_date: string | null;
    department: string | null;
    position: string;
    hire_date: string | null;
    salary: number | null;
};

/** An employee record that may be the candidate's already. */
export type Match = {
    id: number;
    number: string;
    name: string;
    how: 'nik' | 'email' | 'phone';
    /** They no longer work here. */
    former: boolean;
};

/**
 * Said instead of the matches to someone who may not see employee records: only whether one that may
 * be the candidate still works here.
 */
export type OnRecord = 'working' | 'former' | null;

export type ConversionAllowed = {
    create: boolean;
    link: boolean;
    sensitive: boolean;
    payroll: boolean;
};

export type ConversionDraft = {
    mode: 'create' | 'link';
    employee_id: string;
    employee_number: string;
    full_name: string;
    email: string;
    phone: string;
    birth_date: string;
    gender: string;
    department: string;
    position: string;
    address: string;
    hire_date: string;
    employment_type: string;
    contract_end: string;
    nik: string;
    salary: string;
    record_salary: boolean;
    keep_cv: boolean;
    confirm_no_offer: boolean;
    confirm_former: boolean;
};

export type TaskGroup = 'hr' | 'it' | 'ga' | 'employee' | 'manager';

export type TaskKind =
    | 'email'
    | 'laptop'
    | 'access_card'
    | 'documents'
    | 'orientation'
    | 'profile'
    | 'salary'
    | 'other';

export type OnboardingTask = {
    id: number;
    conversion_id: number;
    title: string;
    group: TaskGroup;
    kind: TaskKind;
    due_on: string;
    late: boolean;
    done: boolean;
    done_at: string | null;
    owner_employee_id: number | null;
    owner: string | null;
    requires_evidence: boolean;
    /** The titles of what it still waits for. */
    waiting: string[];
    note: string | null;
    /** The pay still to be entered into payroll. */
    amount: number | null;
    evidence_name: string | null;
    employee: string;
    start_date: string;
};

export type Readiness = 'missing' | 'open' | 'late' | 'done';

/** One new employee on the readiness board. */
export type ReadyRow = {
    conversion_id: number;
    employee_id: number;
    number: string;
    name: string;
    department: string | null;
    position: string | null;
    start_date: string;
    waiting: boolean;
    left: boolean;
    email: Readiness;
    laptop: Readiness;
    access_card: Readiness;
    documents: Readiness;
    orientation: Readiness;
    done: number;
    total: number;
    late: number;
};

export type NewEmployee = {
    id: number;
    number: string;
    name: string;
    department: string | null;
    position: string | null;
    hire_date: string | null;
    waiting: boolean;
    left: boolean;
};

export type Assignee = { id: number; name: string; number: string };

export type TemplateItem = {
    title: string;
    group: TaskGroup;
    kind: TaskKind;
    /** Days from the first day of work; negative is before it. */
    due_days: number;
    owner_employee_id: number | null;
    requires_evidence: boolean;
    /** Other items of the template, by their place in it from 1. */
    depends_on: number[];
};

export type Template = {
    /** Null for the built-in one, which nobody has saved. */
    id: number | null;
    department_id: number | null;
    name: string;
    items: TemplateItem[];
};
