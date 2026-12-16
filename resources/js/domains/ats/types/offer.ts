import type { Progress } from '@/domains/approvals';

export type OfferStatus =
    | 'draft'
    | 'pending_approval'
    | 'approved'
    | 'sent'
    | 'accepted'
    | 'declined'
    | 'expired'
    | 'withdrawn'
    | 'no_response';

export type Outcome = 'accepted' | 'declined' | 'no_response';

/** One version of an application's offer, with what may be done to it now. */
export type Offer = {
    id: number;
    version: number;
    status: OfferStatus;
    job_title: string;
    /** Gross rupiah a month. */
    salary: number;
    start_date: string;
    expires_on: string;
    template_id: number;
    /** Above the requisition's maximum, so it takes a second approval. */
    above_budget: boolean;
    /** As it was sent, or as it would be now; `letter_problem` says why there is none. */
    letter: string | null;
    letter_problem: string | null;
    response_reason: string | null;
    /** As the company reads it, with its time zone. */
    sent_at: string | null;
    answered_at: string | null;
    approval: Progress | null;
    can: {
        send: boolean;
        submit: boolean;
        revise: boolean;
        withdraw: boolean;
        respond: boolean;
        download: boolean;
    };
};

export type Seats = { headcount: number; taken: number; offered: number };

/** What a new offer is written against. */
export type OfferPanel = {
    salary_min: number;
    salary_max: number;
    /** The company's date. */
    today: string;
    templates: { id: number; name: string }[];
    /** Why no offer can be made or sent now. */
    blocked: string | null;
    can_create: boolean;
    seats: Seats;
};

export type OfferDraft = {
    template_id: string;
    job_title: string;
    salary: string;
    start_date: string;
    expires_on: string;
};
