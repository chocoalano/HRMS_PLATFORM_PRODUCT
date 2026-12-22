import type { CandidateSource, DataRequestKind } from './candidate';
import type { TaskGroup, TaskKind } from './onboarding';

export type FunnelStage = { name: string; reached: number; rejected: number; withdrawn: number; drop_off: number };

/** Where the applications of a period got to. */
export type Funnel = { applications: number; stages: FunnelStage[] };

export type TimeLine = {
    requisition_id: number;
    number: string;
    title: string;
    hires: number;
    days_from_opening: number | null;
    days_from_application: number | null;
};

export type SourceLine = {
    source: CandidateSource;
    applications: number;
    hired: number;
    conversion: number;
    cost: number;
    cost_per_hire: number | null;
};

export type StageAge = { name: string; running: number; average_days: number; oldest_days: number };

export type OpeningAge = {
    requisition_id: number;
    number: string;
    title: string;
    days_open: number;
    running: number;
};

export type OfferCounts = {
    sent: number;
    accepted: number;
    declined: number;
    expired: number;
    no_response: number;
    withdrawn: number;
    waiting: number;
    acceptance: number;
};

export type LateLine = { group: TaskGroup; open: number; late: number };

export type ReadyLine = { kind: TaskKind; done: number; open: number; late: number; missing: number };

/** What recruitment's keeper reads beyond the funnel. */
export type Report = {
    time_to_hire: {
        lines: TimeLine[];
        hires: number;
        days_from_opening: number | null;
        days_from_application: number | null;
    };
    sources: SourceLine[];
    stage_ages: StageAge[];
    opening_ages: OpeningAge[];
    offers: OfferCounts;
    late_tasks: LateLine[];
    first_day: { hires: number; ready: number; items: ReadyLine[] };
};

export type SourceCost = { id: number; source: CandidateSource; amount: number; spent_on: string; note: string };

export type ReportSection = 'funnel' | 'time-to-hire' | 'sources' | 'ageing' | 'offers' | 'onboarding';

export type RetentionMode = 'anonymize' | 'delete';

export type RetentionSettings = { months: number; mode: RetentionMode };

/** A request that waits for the next daily run. `name` is empty for who may not open candidates. */
export type WaitingRequest = { candidate_id: number; name: string; kind: DataRequestKind; received_on: string };

export type RequestDraft = { kind: string; method: string; received_on: string };
