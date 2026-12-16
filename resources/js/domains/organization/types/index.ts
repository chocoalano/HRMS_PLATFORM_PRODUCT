export type Department = {
    id: number;
    code: string;
    name: string;
    parent_id: number | null;
    /** Who is asked when an approval rule names the department head. */
    head_employee_id: number | null;
    /** How many people's records name it. */
    people: number;
};

export type Position = {
    id: number;
    code: string;
    title: string;
    level: number;
    department_id: number | null;
    /** How many may hold it, when the company plans that. */
    quota: number | null;
    people: number;
};

export type Branch = { id: number; company: string; name: string };

/** Someone still working here, as far as the structure is concerned. */
export type Person = {
    id: number;
    number: string;
    name: string;
    department: string | null;
    position: string | null;
    branch: string | null;
    has_account: boolean;
};

/** Someone named without saying where they sit. */
export type Colleague = Pick<Person, 'id' | 'number' | 'name'>;

export type LineKind = 'primary' | 'matrix';

export type PlacedPerson = Person & {
    manager_id: number | null;
    matrix: { line_id: number; manager_id: number }[];
};

export type PendingLine = {
    id: number;
    employee_id: number;
    /** None says the employee is to have no manager. */
    manager_id: number | null;
    kind: LineKind;
    effective_from: string;
    reason: string;
};

export type Delegation = {
    id: number;
    manager_id: number;
    delegate_id: number;
    starts_on: string;
    ends_on: string;
    reason: string;
};

export type RouteProblem = 'no_manager' | 'manager_left' | 'no_account' | 'cycle';

export type Route = {
    steps: { employee_id: number; standing_in_for: number | null }[];
    problems: RouteProblem[];
};

export type TeamMember = Person & { kind: LineKind; route: Route };

/** An announcement as someone it is meant for reads it. */
export type Poll = {
    question: string;
    options: string[];
    /** The reader's own vote, as a place in `options`. */
    choice: number | null;
    /** Votes per option, held back from a reader until they have voted. */
    results: number[] | null;
};

export type MyAnnouncement = {
    id: number;
    title: string;
    body: string;
    version: number;
    published_at: string | null;
    read: boolean;
    /** The attached file's name. */
    attachment: string | null;
    poll: Poll | null;
};

/** An announcement as whoever keeps it sees it. */
export type ManagedAnnouncement = {
    id: number;
    title: string;
    body: string;
    audience: 'company' | 'branch' | 'department';
    branch_id: number | null;
    department: string | null;
    version: number;
    status: 'draft' | 'scheduled' | 'published' | 'withdrawn';
    published_at: string | null;
    /** When a scheduled one goes out by itself. */
    publish_at: string | null;
    attachment: string | null;
    poll: Poll | null;
    audience_count: number;
    /** Who opened the version in force. */
    readers: { name: string; read_at: string }[];
};

/** One time zone to choose from: its IANA name and how people name it, "WIB - Asia/Jakarta (UTC+7)". */
export type TimeZoneChoice = {
    name: string;
    label: string;
};
