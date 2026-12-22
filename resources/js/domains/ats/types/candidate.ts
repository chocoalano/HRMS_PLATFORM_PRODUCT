import type { Paginator } from '@/shared/types';

export type CandidateSource = 'referral' | 'job_board' | 'agency' | 'walk_in' | 'career_event' | 'internal' | 'other';

export type CandidateStatus = 'active' | 'hired' | 'rejected' | 'withdrawn' | 'anonymized';

export type ConsentMethod = 'written' | 'email' | 'verbal' | 'uploaded_form';

export type Match = 'email' | 'phone' | 'name_birth';

/** The wording a candidate agrees to, and which wording it is. */
export type ConsentText = { version: string; text: string };

/** A line of the list: nothing that reaches the person. */
export type CandidateRow = {
    id: number;
    full_name: string;
    source: CandidateSource;
    status: CandidateStatus;
    talent_pool: boolean;
    has_cv: boolean;
    consent_until: string | null;
    consent_covers: boolean;
    created_at: string;
};

export type CandidatePage = Paginator<CandidateRow>;

export type ConsentRecord = {
    id: number;
    text_version: string;
    method: ConsentMethod;
    obtained_on: string;
    expires_on: string;
    covers: boolean;
    /** Taken back by the candidate. */
    withdrawn: boolean;
    has_evidence: boolean;
    recorded_by: string;
};

export type Duplicate = { id: number; full_name: string; match: Match };

export type CandidateDetail = CandidateRow & {
    email: string | null;
    phone: string | null;
    birth_date: string | null;
    source_note: string;
    cv: { name: string } | null;
    /** The CV without contacts, for those who interview. */
    shared_cv: { name: string } | null;
    consents: ConsentRecord[];
    duplicates: Duplicate[];
};

/** The form's fields, all as the person types them. The consent is asked of a new record only. */
export type CandidateDraft = {
    full_name: string;
    email: string;
    phone: string;
    birth_date: string;
    source: string;
    source_note: string;
    method: string;
    obtained_on: string;
    evidence: File | null;
};

/** The search and filters of the list. `all` narrows nothing. */
export type ListQuery = { q: string; source: string; status: string; talent_pool: string };

export type ImportRow = {
    /** As a spreadsheet numbers it, the header being row 1. */
    row: number;
    name: string;
    outcome: 'new' | 'duplicate' | 'error';
    message: string;
    existing_id: number | null;
};

export type ImportPreview = { new: number; duplicate: number; error: number; rows: ImportRow[] };

export type DataRequestKind = 'withdrawal' | 'erasure';

/** What a candidate asked to have removed, as someone of the company wrote it down. */
export type DataRequest = {
    id: number;
    kind: DataRequestKind;
    method: ConsentMethod;
    received_on: string;
    recorded_by: string;
    state: 'waiting' | 'cancelled' | 'fulfilled';
    ended_on: string | null;
};

/** The requests of one candidate, and until when their record is kept. */
export type Keeping = { requests: DataRequest[]; kept_until: string | null };
