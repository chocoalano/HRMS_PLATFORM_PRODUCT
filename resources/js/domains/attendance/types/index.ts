export type Zone = 'wib' | 'wita' | 'wit';

export type Site = {
    id: number;
    name: string;
    branch_id: number | null;
    latitude: number;
    longitude: number;
    radius_m: number;
    zone: Zone;
    allowed_networks: string;
    wifi: WifiRow[];
    network_rule: NetworkRule;
};

/** One Wi-Fi of a site; with a BSSID that access point, otherwise any of that name. */
export type WifiRow = { ssid: string | null; bssid: string | null };

/** What follows a punch made off the networks: asked to be reviewed, or refused. */
export type NetworkRule = 'review' | 'block';

export type PersonChoice = { id: number; number: string; name: string };

export type Assignment = {
    id: number;
    employee_id: number;
    employee: string;
    number: string;
    site_id: number;
    flexible: boolean;
    starts_on: string;
    ends_on: string | null;
};

export type BranchChoice = { id: number; label: string };

export type Shift = {
    id: number;
    code: string;
    name: string;
    starts: string;
    ends: string;
    break_minutes: number;
    tolerance_minutes: number;
    overnight: boolean;
};

export type RosterEntry = {
    id: number;
    employee_id: number;
    date: string;
    day_off: boolean;
    label: string;
};

export type SessionStatus =
    | 'off'
    | 'upcoming'
    | 'working'
    | 'present'
    | 'missing_out'
    | 'absent'
    | 'in_review'
    | 'on_leave'
    | 'holiday';

export type Session = {
    date: string;
    shift: string | null;
    day_off: boolean;
    clock_in: string | null;
    clock_out: string | null;
    status: SessionStatus;
    late_minutes: number;
    early_minutes: number;
    half_leave: 'first_half' | 'second_half' | null;
};

export type Place = { name: string; radius_m: number; flexible: boolean };

export type ShiftChoice = { id: number; date: string; label: string };

export type CorrectionStatus = 'pending' | 'approved' | 'rejected' | 'withdrawn';

export type Correction = {
    id: number;
    employee: string;
    date: string;
    shift: string | null;
    clock_in: string | null;
    clock_out: string | null;
    reason: string;
    evidence: string | null;
    status: CorrectionStatus;
    note: string | null;
};

export type FaceStatus = 'not_checked' | 'matched' | 'mismatch' | 'spoof' | 'no_reference' | 'unavailable';

export type FaceResult = { status: FaceStatus; words: string; similarity: number | null };

export type FlaggedPunch = {
    id: number;
    employee: string;
    direction: 'in' | 'out';
    at: string;
    site: string;
    distance_m: number;
    outside: boolean;
    unscheduled: boolean;
    low_accuracy: boolean;
    mocked: boolean;
    off_network: boolean;
    /** Made at a kiosk, with what came of the face there. */
    at_kiosk: boolean;
    face: FaceResult | null;
    ip: string | null;
    wifi: string | null;
    reason: string | null;
    selfie: boolean;
    offline_sent: string | null;
};

export type ReportRow = Session & {
    employee_id: number;
    name: string;
    department: string | null;
    age_days: number;
    overdue: boolean;
};

export type Recap = {
    name: string;
    number: string;
    department: string | null;
    days_present: number;
    late_days: number;
    late_minutes: number;
    early_minutes: number;
    exceptions: number;
};

export type ReportFilters = { date: string; month: string; site: number | null; department: string | null };

export type Holiday = { id: number; day: string; name: string };

/** A shift someone could put up or ask for. */
export type ShiftOffer = { id: number; name: string; date: string; label: string };

export type SwapStatus = 'asked' | 'agreed' | 'approved' | 'declined' | 'rejected' | 'cancelled';

export type Swap = {
    id: number;
    status: SwapStatus;
    requester: string;
    colleague: string;
    requester_date: string;
    requester_shift: string | null;
    colleague_date: string;
    colleague_shift: string | null;
    reason: string;
    note: string | null;
    lapsed: boolean;
    can_answer: boolean;
    can_cancel: boolean;
};

export type Machine = {
    id: number;
    name: string;
    site_id: number;
    last_seen: string | null;
    /** Set for a machine that sends on its own. */
    serial_number: string | null;
    allowed_networks: string;
    reads_status: boolean;
    unknown_pins: string[];
};

export type MachinePin = { employee_id: number; employee: string; pin: string };

/** A tablet shared by a site's people. Its token is never kept, so none is here. */
export type Kiosk = {
    id: number;
    name: string;
    site_id: number;
    face_policy: 'photo' | 'verify';
    last_seen: string | null;
};

/** Whose face is kept, and since when. What was kept stays behind. */
export type EnrolledFace = {
    employee_id: number;
    employee: string;
    number: string;
    provider: string;
    enrolled_at: string;
};

/** A column by its place, counted from 0, or by the name over it. */
export type ColumnRef = number | string;

export type LogMapping = {
    header_row: boolean;
    pin: ColumnRef;
    time: { date: ColumnRef; clock?: ColumnRef | null; order: 'ymd' | 'dmy' | 'mdy' };
    zone?: Zone | null;
    status?: { column: ColumnRef; in: string[]; out: string[] } | null;
    direction?: 'column' | 'auto';
};

export type LogProfile = { id: number; name: string; mapping: LogMapping };

/** How far the roster covers the team on one day. */
export type Coverage = { date: string; people: number; scheduled: number; off: number; unscheduled: number };

/** One branch's month, to set beside the others. */
export type BranchRecap = {
    branch: string;
    people: number;
    /** Shifts that have been and for which someone was expected. */
    due: number;
    present: number;
    late: number;
    late_minutes: number;
    absent: number;
    /** `present` as a percentage of `due`. */
    rate: number;
};
