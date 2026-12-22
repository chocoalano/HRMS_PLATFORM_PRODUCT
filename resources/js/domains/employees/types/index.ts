import type { Route } from '@/domains/organization';

export type EmployeeStatus = 'active' | 'inactive' | 'terminated' | 'resigned' | 'incoming';

export type Gender = 'male' | 'female';

/** How many employees the tenant has, whatever a list is filtered by. */
export type StatusCounts = {
    all: number;
    active: number;
    inactive: number;
    terminated: number;
    resigned: number;
    /** Not in `all`: they have not started yet. */
    incoming: number;
};

/** An employee as the employee pages receive it. Dates are `YYYY-MM-DD`. */
export type Employee = {
    id: number;
    employee_number: string;
    full_name: string;
    email: string | null;
    phone: string | null;
    birth_date: string | null;
    gender: Gender | null;
    department: string | null;
    position: string | null;
    hire_date: string | null;
    status: EmployeeStatus;
    address: string | null;
    user_id: number | null;
    created_at: string;
    updated_at: string;
};

/** The numbers that identify an employee to the state, an insurer and the bank, in full or masked. */
export type Identity = {
    nik: string | null;
    npwp: string | null;
    bpjs_health: string | null;
    bpjs_employment: string | null;
    ptkp_status: string | null;
    bank_name: string | null;
    bank_account: string | null;
    bank_holder: string | null;
};

/** What a person may ask to have changed on their record. Each change is decided by someone else. */
export type ProfileField = 'full_name' | 'birth_date' | 'gender' | keyof Identity;

export type ProfileRequestState = 'pending' | 'approved' | 'rejected' | 'cancelled';

export type ChangeValue = { field: ProfileField; value: string; current: string | null };

/** A request as its owner reads it back: the numbers masked. */
export type OwnChange = {
    id: number;
    fields: ProfileField[];
    values: ChangeValue[];
    status: ProfileRequestState;
    note: string | null;
    created_at: string;
    decided_at: string | null;
};

/** A request in HR's queue: which fields, and nothing of what is in them. */
export type WaitingChange = {
    id: number;
    employee: string;
    employee_number: string;
    fields: ProfileField[];
    has_evidence: boolean;
    created_at: string;
};

export type ChangeReview = {
    id: number;
    employee: string;
    employee_number: string;
    values: ChangeValue[];
    status: ProfileRequestState;
    note: string | null;
    created_at: string;
    evidence_url: string | null;
    own: boolean;
};

/** Where an employee's login stands. `message` says why, when the platform refused or failed. */
export type AccessState = 'none' | 'invited' | 'active' | 'failed' | 'revoking' | 'revoked' | 'revoke_failed';

export type Access = {
    state: AccessState;
    message: string | null;
};

/** What keeps an employee from being invited, as far as their email goes. */
export type EmailProblem = 'missing' | 'duplicate';

/** What the list is narrowed by, as the server read it from the address. */
export type EmployeeFilters = {
    q: string | null;
    status: EmployeeStatus | null;
    department: string | null;
    page: number | null;
};

/** A person's account in this organisation, as the screen that links one lists it. */
export type LinkedAccount = {
    id: number;
    name: string;
    email: string;
};

/** A row of the employee list. */
export type ListedEmployee = Employee & {
    access: Access;
    email_problem: EmailProblem | null;
};

export type EmploymentType = 'permanent' | 'contract' | 'probation' | 'intern' | 'freelance';

/** One change of someone's employment. `position` and `department` are only what it changed. */
export type Movement =
    | 'placement'
    | 'renewal'
    | 'permanent'
    | 'promotion'
    | 'mutation'
    | 'demotion'
    | 'termination'
    | 'resignation'
    | 'correction';

export type EmploymentChange = {
    id: number;
    movement: Movement;
    branch: string | null;
    manager_id: number | null;
    /** It starts inside a pay period. */
    prorate: boolean;
    decision_note: string | null;
    employment_type: EmploymentType;
    position: string | null;
    department: string | null;
    contract_end: string | null;
    effective_date: string;
    reason: string;
    state: 'proposed' | 'waiting' | 'applied' | 'rejected' | 'cancelled';
    cancel_reason: string | null;
    affects_salary: boolean;
    document_id: number | null;
    /** An ending of someone who never came to work: the seat they held in recruitment opens again. */
    never_started: boolean;
};

export type PersonName = { id: number; number: string; name: string };

/** What the form of a change can be filled with. */
/** The names the company keeps; a list that is empty leaves its field typed. */
export type StructureNames = {
    departments: string[];
    positions: string[];
};

export type EmploymentChoices = StructureNames & {
    branches: { id: number; name: string }[];
    /** Those still here, for the new manager. */
    people: PersonName[];
};

/** A change on the approvals page. */
export type Approval = {
    employee_id: number;
    /** The reader asked for it, and so can't decide it. */
    mine: boolean;
    route: Route | null;
    change: EmploymentChange;
};

export type PendingLine = {
    id: number;
    employee_id: number;
    manager_id: number | null;
    kind: 'primary' | 'matrix';
    effective_from: string;
    reason: string;
    mine: boolean;
};

/** How someone is employed now (`null` when nothing was recorded), and how that came about. */
export type Employment = {
    current: EmploymentChange | null;
    history: EmploymentChange[];
};

export type AssetKind = 'laptop' | 'phone' | 'vehicle' | 'access_card' | 'other';

/** Something of the company's that an employee was given. `returned_on` is `null` while they hold it. */
export type Asset = {
    id: number;
    code: string | null;
    kind: AssetKind;
    name: string;
    serial: string | null;
    condition: string | null;
    handed_over_on: string;
    returned_on: string | null;
    return_condition: string | null;
};

export type DocumentKind = 'ktp' | 'npwp' | 'kk' | 'contract' | 'sp1' | 'sp2' | 'sp3' | 'kitas' | 'passport' | 'cv';

/** One of an employee's papers, as far as the pages know it: the file is fetched on its own. */
export type EmployeeDocument = {
    id: number;
    kind: DocumentKind;
    name: string;
    size: number;
    expires_on: string | null;
};

type ReportedEmployee = { employee_id: number; employee_number: string; full_name: string };

/** An agreement in force that ends within ninety days, or already has (`days_left` below zero). */
export type EndingContract = ReportedEmployee & {
    ends: string;
    days_left: number;
    /** Their primary manager; `null` when none is set. */
    manager: string | null;
    /** A change already asked for this person; `null` while nothing is decided. */
    decision: { movement: Movement; approved: boolean; effective_date: string } | null;
};

/** Someone still working without one of the papers every record should hold. */
export type MissingDocuments = ReportedEmployee & { missing: DocumentKind[] };

/** Someone who left and still has something of the company's. */
export type UnreturnedAssets = ReportedEmployee & { assets: string[] };

export type AssetStatus = 'available' | 'assigned' | 'maintenance' | 'lost';

/** One thing of the company's inventory. `holder` is who has it, while someone does. */
export type InventoryAsset = {
    id: number;
    code: string;
    kind: AssetKind;
    name: string;
    serial: string | null;
    status: AssetStatus;
    holder: { id: number; full_name: string } | null;
};

/** One change to a master record: what each field was and became, from when, why and by whom. */
export type HistoryEntry = {
    id: number;
    changes: { field: string; before: string | null; after: string | null }[];
    reason: string;
    effective_date: string;
    source: 'form' | 'import' | 'profile' | 'system';
    /** `null` for what the system did on its own. */
    actor: string | null;
    created_at: string;
};

/** A page of a list the server cuts up. */
export type Paged<T> = {
    data: T[];
    prev_page_url: string | null;
    next_page_url: string | null;
    total: number;
    from: number | null;
    to: number | null;
};

/** One thing someone did with confidential data. */
export type AccessLogEntry = {
    id: number;
    action: string;
    subject: string | null;
    actor: string | null;
    meta: { format?: string; count?: number; rows?: number };
    created_at: string;
};

export type ImportRun = {
    id: number;
    file_name: string;
    outcome: 'imported' | 'rejected';
    created: number;
    updated: number;
    errors: { row: number; column: string; message: string }[];
    error_count: number;
    actor: string | null;
    created_at: string;
};

export type ReconciliationSource = 'finance' | 'branch';

/** One difference between HRMS and a list kept elsewhere. */
export type ReconciliationIssue = {
    id: number;
    source: ReconciliationSource;
    employee_number: string;
    field: string;
    hrms_value: string | null;
    source_value: string | null;
    owner_sub: string | null;
    owner: string | null;
    due_on: string;
    overdue: boolean;
};

/** Who a line of a report or check is about. */
export type NamedRecord = {
    employee_id: number;
    employee_number: string;
    full_name: string;
};

export type ReconciliationChecks = {
    duplicates: { field: 'email' | 'phone' | 'full_name'; employees: NamedRecord[] }[];
    unlinked: NamedRecord[];
    stale_documents: (NamedRecord & { kind: DocumentKind; name: string; expired_on: string | null })[];
    unsigned: UnsignedLetter[];
};

/** The documents a template may make; what is signed is filed under the same kind. */
export type LetterKind = Extract<DocumentKind, 'contract' | 'sp1' | 'sp2' | 'sp3'>;

export type DocumentTemplate = { id: number; name: string; kind: LetterKind; body: string };

export type SignatureState = 'draft' | 'sent' | 'viewed' | 'signed' | 'declined';

export type SignatureRequest = {
    id: number;
    title: string;
    kind: LetterKind;
    state: SignatureState;
    letter: string;
    hr_name: string | null;
    hr_signed_at: string | null;
    signer_name: string | null;
    signed_at: string | null;
    declined_at: string | null;
    decline_reason: string | null;
    /** The signed copy among the employee's documents. */
    document_id: number | null;
    created_at: string;
};

export type UnsignedLetter = {
    employee: NamedRecord;
    title: string;
    state: SignatureState;
    reason: string | null;
    sent_at: string | null;
};

/** A request for the file of identity numbers, which someone else has to approve. */
export type IdentityExportRequest = {
    id: number;
    purpose: string;
    format: 'xlsx' | 'csv';
    status: EmployeeStatus | null;
    state: 'pending' | 'approved' | 'rejected' | 'expired';
    requested_by: string;
    decided_by: string | null;
    created_at: string;
    expires_at: string | null;
    mine: boolean;
};

export type IdentityExports = {
    requests: IdentityExportRequest[];
    other_approvers: number;
};

export type OffboardingItem = 'assets' | 'access' | 'reports' | 'payroll' | 'handover' | 'retention';

/** One thing to settle for someone who left. */
export type OffboardingLine = {
    key: OffboardingItem;
    /** A person confirms it; the rest follow from the records. */
    manual: boolean;
    done: boolean;
    /** How many are still open, for those that are counted. */
    remaining: number | null;
    ticked_by: string | null;
    ticked_at: string | null;
};

/** Who came and who went in one month. */
export type TurnoverMonth = {
    month: string;
    joined: number;
    left: number;
    headcount: number;
    /** Those who left, as a percentage of the average headcount. */
    rate: number;
};
