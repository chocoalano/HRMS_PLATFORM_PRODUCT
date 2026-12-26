/** One step of getting started, as the dashboard is given it. */
export type Step = {
    key:
        | 'roles'
        | 'structure'
        | 'employees'
        | 'sites'
        | 'shifts'
        | 'assignments'
        | 'linked'
        | 'my_site'
        | 'first_punch';
    done: boolean;
    /** The person may do it themselves; otherwise they wait for someone who may. */
    allowed: boolean;
    /** The application works without it. */
    optional: boolean;
};

/** How much of a person a field, or a report, gives away. A report has no `restricted` class. */
export type Classification = 'internal' | 'confidential' | 'sensitive';

export type FieldKind = 'bool' | 'int' | 'money' | 'text' | 'date';

/** A field the builder may offer: what the dataset's allowlist lists, with what the server knows of it. */
export type OfferedField = { name: string; kind: FieldKind; class: Classification };

/** A dataset and the fields of its allowlist; nothing else of what it holds. */
export type Dataset = { key: string; fields: OfferedField[] };

/** How far the reader's view reaches. */
export type Reach = {
    audience: 'company' | 'branches' | 'department' | 'team' | 'own';
    branches: number[];
};

/** A value in a filter, with its kind said out loud. */
export type Operand =
    | { type: 'text'; value: string }
    | { type: 'int'; value: number }
    | { type: 'money'; value: number }
    | { type: 'bool'; value: boolean }
    | { type: 'date'; value: string };

export type ReportFilter =
    | { op: 'is'; field: string; value: Operand }
    | { op: 'in'; field: string; values: Operand[] }
    | { op: 'between'; field: string; from: Operand; to: Operand };

export type AggregateFn = 'count' | 'sum' | 'avg' | 'min' | 'max';

export type Aggregation = { function: AggregateFn; field?: string | null };

export type Order = { field: string; direction: 'asc' | 'desc' };

/** What a report is made of. A detail report lists `fields`; a summary one groups and adds up. */
export type ReportSpec = {
    dataset: string;
    fields: string[];
    filters: ReportFilter[];
    group_by: string[];
    aggregates: Aggregation[];
    order_by: Order[];
    retain_days?: number | null;
};

export type Report = {
    id: string;
    name: string;
    visibility: 'private' | 'shared';
    mine: boolean;
    archived: boolean;
    version: number;
    class: Classification | null;
    spec: ReportSpec;
};

export type RunStatusName = 'queued' | 'running' | 'succeeded' | 'failed' | 'expired' | 'cancelled';

/** Where a run's figures came from. */
export type LineageData = {
    dataset: string;
    report_version: number;
    period: { from: string; to: string };
    as_of: string;
    rows_read: number;
    metric_versions: { metric: string; version: number }[];
    snapshots: unknown[];
    certification: string;
};

export type EffectiveScope = { audience: Reach['audience']; people: number | null; branches: number[] };

export type Run = {
    id: string;
    report_id: string;
    version: number;
    kind: 'preview' | 'run';
    status: RunStatusName;
    dataset: string;
    params: { period?: { from: string; to: string } | null; filters: ReportFilter[] };
    effective_scope: EffectiveScope | null;
    row_count: number | null;
    as_of: string | null;
    lineage: LineageData | null;
    certification: string | null;
    output_available: boolean;
    output_expires_at: string | null;
    error: string | null;
    created_at: string;
    finished_at: string | null;
};

export type ExportStatus = 'pending' | 'rejected' | 'approved' | 'revoked' | 'expired' | 'spent';

/** A request for the file of a run, as its asker reads it. The mark printed on the file stays on the server. */
export type Export = {
    id: number;
    report_id: string;
    run_id: string;
    status: ExportStatus;
    class: Classification;
    format: 'csv' | 'xlsx' | 'pdf';
    purpose: string | null;
    expires_at: string | null;
    downloads_left: number;
    created_at: string;
};

/** A request that waits for the reader to agree to it. */
export type Awaiting = {
    id: number;
    run_id: string;
    asker: string | null;
    class: Classification;
    format: 'csv' | 'xlsx' | 'pdf';
    purpose: string;
    created_at: string;
};

/** What the reader may do on these pages. */
export type Can = { manage: boolean; export: boolean; approve: boolean };

/** The first rows of a report, shown once. */
export type Preview = {
    run_id: string;
    columns: string[];
    rows: (string | number | boolean | null)[][];
    total: number;
    effective_scope: EffectiveScope | null;
    certification: string | null;
};

export type LogLine = {
    at: string;
    source: 'request' | 'trail';
    kind: 'identity' | 'report' | 'domain';
    label: string;
    by: string | null;
    decided_by: string | null;
    purpose: string | null;
    run_id: string | null;
    rows: number | null;
    decision: string | null;
    class: string | null;
    downloads: number | null;
    revoked: boolean;
    ungated: boolean;
};

export type LogView = { entries: LogLine[]; ungated: number };

// The pages of the trail, the findings, who holds what, and how long rows are kept.

export type AuditCategory = 'change' | 'decision' | 'access' | 'export' | 'security' | 'integration' | 'system';

/** What the reader of the trail may do: keeping it is `audit.manage`, apart from reading it. */
export type AuditCan = { manage: boolean };

export type TrailActor = { sub: string; name: string | null };

export type TrailSubject = { text: string; kind: string | null; id: number | null; name: string | null };

export type CorrectionKind = 'annotation' | 'supersedes';

/** A note beside a row. The row is never changed. */
export type TrailCorrection = {
    id: number;
    audit_event_id: number;
    kind: CorrectionKind;
    reason: string;
    by: string;
    at: string;
};

/** A row of the trail as the server let it through: `meta` is only what the taxonomy allows, or nothing. */
export type TrailEntry = {
    id: number;
    at: string;
    actor: TrailActor | null;
    action: string;
    label: string | null;
    category: AuditCategory | null;
    sensitive: boolean;
    subject: TrailSubject | null;
    correlation_id: string | null;
    purpose: string | null;
    meta: Record<string, unknown> | null;
    before: string | null;
    after: string | null;
    corrections: TrailCorrection[];
};

export type TrailPage = { entries: TrailEntry[]; next: number | null };

export type TrailHop = {
    source: 'outbox' | 'delivery';
    name: string;
    subject: TrailSubject;
    at: string;
    state: string;
    attempts: number;
};

export type TrailChain = { correlation_id: string; audit: TrailEntry[]; hops: TrailHop[] };

/** What the filter of the trail holds; empty text is "not narrowed by this". */
export type TrailFilters = {
    actor: string;
    action: string;
    category: string;
    object: string;
    from: string;
    until: string;
    correlation_id: string;
};

export type Option = { value: string; label: string };

export type ActionOption = Option & { category: string | null };

export type FindingSeverity = 'low' | 'medium' | 'high';

export type FindingStatus = 'open' | 'acknowledged' | 'dismissed';

export type Finding = {
    id: string;
    rule: string;
    rule_label: string;
    actor: TrailActor;
    window_start: string;
    window_end: string;
    count: number;
    severity: FindingSeverity;
    /** How many rows of the trail the finding rests on. */
    evidence: number;
    status: FindingStatus;
    handled_by: string | null;
    handled_at: string | null;
    note: string | null;
    detected_at: string;
};

export type RuleText = Option & { text: string };

export type PrivilegeRoute = { kind: 'role' | 'direct' | 'platform'; role: string | null; since: string | null };

export type PrivilegeHolder = { name: string; routes: PrivilegeRoute[] };

export type PrivilegeLine = { permission: string; holders: PrivilegeHolder[] };

export type PrivilegeReport = { lines: PrivilegeLine[]; as_of: string };

export type RetentionRule = {
    category: AuditCategory;
    label: string;
    years: number | null;
    set_by: string | null;
    updated_at: string | null;
};

export type HoldScope =
    | { kind: 'object'; object: string }
    | { kind: 'actor'; actor: string }
    | { kind: 'period'; from: string; until: string };

export type LegalHold = {
    id: number;
    scope: HoldScope;
    reason: string;
    placed_by: string;
    placed_at: string;
    released: { by: string; at: string; reason: string } | null;
};

export type DisposableReport = {
    rules: RetentionRule[];
    months: { category: AuditCategory; label: string; month: string; count: number }[];
    total: number;
    as_of: string;
};

export type RetentionLimits = { min: number; max: number };

/** What a hold is made of while it is typed. */
export type HoldDraft = {
    scope: 'object' | 'actor' | 'period';
    object: string;
    actor: string;
    from: string;
    until: string;
    reason: string;
};

/** What a number is a number of. */
export type Unit = 'people' | 'percent' | 'hours' | 'days' | 'rupiah';

/** One bar of a breakdown; `below` stands in for the number when too few people are in the group. */
export type CardBar = { group: string; key: string; value: number | null; below: number | null; rate: number | null };

/** What a figure says, in a shape the page draws. */
export type Measure =
    | { kind: 'number'; value: number; unit: Unit }
    | { kind: 'empty' }
    | { kind: 'hidden'; below: number }
    | { kind: 'bars'; bars: CardBar[] }
    | {
          kind: 'variance';
          period: string;
          previous_period: string | null;
          gross: number;
          previous_gross: number | null;
          change: number | null;
          percent: number | null;
      };

export type Days = { from: string; to: string };

/** What a figure is set against: the same days of last month, or the whole of it. */
export type ComparisonBasis = 'same_days' | 'last_full_month';

/** One month of a trend; no value when the month could not be said. */
export type TrendPoint = { month: string; value: number | null };

export type Readout = {
    period: Days;
    value: Measure;
    earlier: { period: Days; value: Measure; basis: ComparisonBasis } | null;
    change: { amount: number; percent: number | null } | null;
    trend: TrendPoint[];
    as_of: string;
    source: { dataset: string; rows: number; snapshot: string | null };
};

export type MetricClass = 'operational' | 'payroll' | 'legal';

/** A metric as the dashboard draws it. */
export type Card = {
    metric: string;
    name: string;
    version: number;
    class: MetricClass;
    /** Certified at the version in force; otherwise it is labelled. */
    certified: boolean;
    state: 'ready' | 'failed';
    figure: Readout | null;
};

export type Persona = 'executive' | 'hr' | 'manager';

/** Who the dashboard is for and over which days. */
export type Board = {
    persona: Persona | null;
    offered: Persona[];
    audience: string;
    period: Days;
};

/** A branch or a department: its name and its people, which is `<5` for too few, and the figure unless it is. */
export type Group = { label: string; people: number | string; value: Measure | null };

export type Detail = { card: Card; branches: Group[] | null; departments: Group[] | null };

/** A metric of the catalog as the code defines it. */
export type MetricDefinition = {
    key: string;
    name: string;
    version: number;
    formula: string;
    dataset: string;
    aggregate: string;
    class: MetricClass;
    sensitivity: Classification;
    floor: string;
    owner_role: string;
    freshness: 'live' | 'locked_period';
};

export type CertificationState = 'draft' | 'certified' | 'retired';

/** A metric with what the tenant decided about it. */
export type CatalogRow = MetricDefinition & {
    state: CertificationState;
    standing: 'official' | 'unofficial' | 'hidden';
    owner: string | null;
    certified_version: number | null;
    certified_by: string | null;
    certified_at: string | null;
    /** What it was checked against; only the manager of analytics is told. */
    note: string | null;
};

export type OwnerChoice = { value: string; label: string };

export type CatalogCan = { manage: boolean };

/** What a tenant sets about watching access; a number is whole, and the hours are those of the day. */
export type WatchSettings = {
    burst_accesses: number;
    burst_minutes: number;
    distinct_employees: number;
    refusals: number;
    hours_from: number;
    hours_until: number;
    weekend_rest: boolean;
};

/** The least and the most of each number, as the server holds them. */
export type WatchLimits = Record<Exclude<keyof WatchSettings, 'weekend_rest'>, [number, number]>;
