export type Endpoint = {
    url: string;
    active: boolean;
    /** That a secret is kept. The secret itself is never sent to a page. */
    has_secret: boolean;
    last_test_at: string | null;
    last_test_status: number | null;
};

export type DeliveryStatus = 'pending' | 'accepted' | 'failed' | 'cancelled';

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
