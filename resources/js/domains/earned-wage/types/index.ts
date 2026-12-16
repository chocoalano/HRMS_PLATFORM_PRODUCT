export type WithdrawalStatus = 'requested' | 'paid' | 'failed' | 'unknown';
export type Repayment = 'open' | 'carried' | 'deducted' | 'failed' | 'waived';
export type FeeKind = 'none' | 'fixed' | 'percent';
export type FeeBearer = 'employee' | 'company';
export type Provider = 'sandbox' | 'http_v1';
export type Sandbox = 'paid' | 'failed' | 'unknown';

/** The company's rules for withdrawing. The provider's secret is never sent to a page. */
export type Policy = {
    enabled: boolean;
    provider: Provider;
    provider_url: string | null;
    has_secret: boolean;
    sandbox: Sandbox;
    percent_cap: number;
    min_amount: number;
    max_amount: number;
    max_per_period: number;
    min_service_months: number;
    fee_kind: FeeKind;
    /** Rupiah for a fixed fee, basis points (1/100 of a percent) for a percentage. */
    fee_value: number;
    fee_bearer: FeeBearer;
    terms_text: string;
    terms_version: number;
    declared_at: string | null;
    declaration_version: string | null;
};

export type Withdrawal = {
    id: number;
    period: string;
    requested_on: string;
    amount: number;
    fee: number;
    fee_bearer: FeeBearer;
    /** What pay takes back for it. */
    owed: number;
    status: WithdrawalStatus;
    repayment: Repayment;
    provider: Provider;
    provider_reference: string | null;
    last_error: string | null;
    note: string | null;
    who: string | null;
    number: string | null;
    needs_attention: boolean;
    settled_at: string | null;
    created_at: string;
};

/** What a person may draw now and what they have drawn. */
export type Position = {
    policy: Policy;
    /** Why they cannot draw, in words; null when they can. */
    blocked: string | null;
    period: string | null;
    earned: number;
    installments: number;
    statutory: number;
    room: number;
    available: number;
    made_in_period: number;
    consented: boolean;
    history: Withdrawal[];
};

export type Tally = { key: string; name: string; withdrawals: number; owed: number };

export type Exposure = {
    outstanding: number;
    in_doubt: number;
    failed_repayments: number;
    by_period: Tally[];
    by_employee: Tally[];
    attention: Withdrawal[];
};
