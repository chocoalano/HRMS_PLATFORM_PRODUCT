export type Endpoint = {
    url: string;
    active: boolean;
    /** That a secret is kept. The secret itself is never sent to a page. */
    has_secret: boolean;
    last_test_at: string | null;
    last_test_status: number | null;
};

export type DeliveryStatus = 'pending' | 'accepted' | 'failed' | 'cancelled' | 'discarded';

export type Delivery = {
    id: number;
    event: string;
    key: string;
    subject: string;
    status: DeliveryStatus;
    attempts: number;
    resends: number;
    last_status: number | null;
    last_error: string | null;
    last_attempt_at: string | null;
    next_attempt_at: string | null;
    accepted_at: string | null;
    failed_at: string | null;
    created_at: string;
};

export type ReaderProvider = 'sandbox' | 'http_v1';
export type SandboxReading = 'read' | 'empty' | 'failed';

/** Where receipts are read. The secret is never sent to a page. */
export type Reader = {
    enabled: boolean;
    provider: ReaderProvider;
    url: string | null;
    has_secret: boolean;
    sandbox: SandboxReading;
    declared_at: string | null;
    declaration_version: string | null;
};

export type SecretKind = 'sealed' | 'env';
export type EventClass = 'operational' | 'personal' | 'financial';

/** What a page may know of a subscription: of a sealed secret only that there is one. */
export type Subscription = {
    id: number;
    name: string;
    url: string;
    patterns: string[];
    secret_kind: SecretKind;
    /** `env:NAME` for a variable; nothing for a sealed secret. */
    secret_reference: string | null;
    active: boolean;
    failures: number;
    rotated_at: string | null;
    created_at: string;
    data_classes: EventClass[];
    free_text_events: string[];
    /** The variable it names no longer starts with this organisation's prefix: it needs to be replaced. */
    secret_stale: boolean;
};

/** An event of the catalog, that a pattern can ask for. */
export type CatalogEvent = {
    name: string;
    description: string;
    class: EventClass;
    /** Set when a newer version replaces it: broad patterns no longer send it; naming it still does. */
    deprecated: string | null;
};

/** What the server asks of a secret and of a subscription. */
export type SecretRules = {
    env_prefix: string;
    min_length: number;
    max_length: number;
    max_patterns: number;
    max_subscriptions: number;
};

export type SecretMode = SecretKind;

/** How the secret of a subscription is kept now, as the page was told. */
export type SavedSecret = { kind: SecretKind; reference: string | null };

export type DeadLetterSource = 'outbox' | 'webhook' | 'accounting' | 'inbox' | 'notification';

/** One item that waits for a person. It holds nothing of what was sent. */
export type DeadLetter = {
    source: DeadLetterSource;
    id: number;
    event: string;
    reference: string;
    target: string | null;
    attempts: number;
    error: string | null;
    failed_at: string;
};

/** One item of the queue with its content as the catalog allows it to be shown: only the keys it promises. */
export type DeadLetterItem = DeadLetter & {
    content: Record<string, string | number | boolean | null | unknown[]> | string;
};

export type ReconciliationKind = 'internal' | 'list';

export type ReconciliationLimits = { max_ids: number; max_bytes: number; reported_rows: number };

export type SubscriptionChoice = { id: number; name: string; active: boolean };

export type ReconciliationRun = {
    id: number;
    kind: ReconciliationKind;
    /** The name of the subscription a list was checked against. */
    subscription: string | null;
    window_from: string;
    window_to: string;
    published: number;
    received: number | null;
    matched: number;
    missing: number;
    unknown: number;
    duplicates: number;
    orphans: number;
    recreated: number;
    redelivered: number;
    redelivered_at: string | null;
    created_at: string;
    /** What the receiver lacks can be sent again, once. */
    can_redeliver: boolean;
};

export type ReconciliationDetail = ReconciliationRun & {
    missing_ids: string[];
    missing_total: number;
    unknown_ids: string[];
    unknown_total: number;
};

export type HealthStatus = 'healthy' | 'degraded' | 'failed' | 'not_configured' | 'managed';
export type ConnectionKind = 'outbox' | 'subscription' | 'accounting' | 'inbox' | 'machines' | 'email' | 'sso';

export type HealthConnection = {
    key: string;
    kind: ConnectionKind;
    name: string;
    status: HealthStatus;
    oldest_waiting_seconds: number | null;
    tried: number;
    errors: number;
    error_percent: number | null;
    latency: { p50_ms: number; p95_ms: number } | null;
    last_success_at: string | null;
    /** Seconds since the machine that has been silent longest was heard from. */
    freshness_seconds: number | null;
    known: { label: string; count: number }[];
};

export type Health = { at: string; worst: HealthStatus; connections: HealthConnection[] };

export type Severity = 'S1' | 'S2' | 'S3' | 'S4';
export type IncidentStatus = 'open' | 'acknowledged' | 'mitigated' | 'resolved';
export type IncidentKind = 'manual' | 'dead_letters';
export type ReferenceKind = 'delivery' | 'event' | 'run' | 'subscription';
export type IncidentStep = 'acknowledge' | 'mitigate' | 'resolve';

/** One half of the clock of the service level; there is one only where a target was agreed. */
export type Phase = {
    target_minutes: number;
    due_at: string;
    done_at: string | null;
    breached: boolean;
    overrun: boolean;
};

export type Incident = {
    id: number;
    kind: IncidentKind;
    severity: Severity;
    title: string;
    reference: { kind: ReferenceKind; id: string } | null;
    status: IncidentStatus;
    /** The system opened it, not a person. */
    automatic: boolean;
    /** By name; a fixed sentence when the account is gone; none when the system opened it. */
    opened_by: string | null;
    opened_at: string;
    responded_by: string | null;
    responded_at: string | null;
    mitigated_at: string | null;
    mitigation: string | null;
    resolved_at: string | null;
    resolved_by: string | null;
    resolution: string | null;
    clock: { respond: Phase | null; restore: Phase | null };
};

/** What the client agreed to for a severity; empty until it has. */
export type SlaTarget = { severity: Severity; respond_minutes: number | null; restore_minutes: number | null };
