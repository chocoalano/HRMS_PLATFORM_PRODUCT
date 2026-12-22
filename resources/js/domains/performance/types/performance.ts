export type CycleStatus = 'draft' | 'goal_setting' | 'in_progress' | 'review' | 'calibration' | 'published' | 'closed';
export type Cadence = 'weekly' | 'biweekly' | 'monthly';
export type ScopeKind = 'all' | 'departments' | 'branches';
export type PlanStatus = 'draft' | 'submitted' | 'approved' | 'returned';
export type GoalLevel = 'company' | 'department' | 'individual';
export type GoalKind = 'kpi' | 'okr';
export type Direction = 'maximize' | 'minimize' | 'binary';
export type CompetencyTarget = 'all' | 'department' | 'position';

export type CycleSettings = {
    kpi_weight: number;
    competency_weight: number;
    scale_labels: string[];
    relation_weights: { manager: number; self_assessment: number; peer: number; subordinate: number };
    anonymity_threshold: number;
    achievement_cap: number;
};

export type Cycle = {
    id: number;
    name: string;
    starts_on: string;
    ends_on: string;
    join_until: string;
    scope_kind: ScopeKind;
    scope_names: string[];
    cadence: Cadence;
    status: CycleStatus;
    settings: CycleSettings;
};

export type CycleOption = { id: number; name: string; status: CycleStatus };

/** One person of a cycle and where their goals stand. Numbers with decimals come as text. */
export type Member = {
    employee_id: number;
    name: string;
    number: string;
    department: string | null;
    position: string | null;
    manager: string | null;
    has_left: boolean;
    plan_status: PlanStatus;
    goals: number;
    total_weight: number;
    progress: string;
};

export type Measure = {
    id: number;
    title: string;
    direction: Direction;
    target: string;
    unit: string;
    actual: string | null;
    actual_on: string | null;
    achievement: string;
};

export type Checkin = {
    id: number;
    checked_on: string;
    author: string;
    note: string;
    values: { title: string; value: string; unit: string }[];
    evidence_name: string | null;
};

export type Goal = {
    id: number;
    level: GoalLevel;
    department: string | null;
    parent_id: number | null;
    parent_title: string | null;
    kind: GoalKind;
    title: string;
    description: string;
    weight: number;
    achievement: string;
    measures: Measure[];
    checkins: Checkin[];
};

export type PlanReview = {
    action: 'submitted' | 'approved' | 'returned';
    version: number;
    note: string | null;
    actor: string;
    on: string;
    goals: { title: string; weight: number; measures: string[] }[];
};

/** One person's goals, and what whoever is looking may do with them. */
export type Plan = {
    employee_id: number;
    name: string;
    manager: string | null;
    status: PlanStatus;
    note: string | null;
    total_weight: number;
    progress: string;
    goals: Goal[];
    reviews: PlanReview[];
    can_edit: boolean;
    can_decide: boolean;
    can_check_in: boolean;
};

export type ParentOption = { id: number; level: GoalLevel; department: string | null; title: string };

export type PersonOption = { id: number; name: string; number: string };

export type Competency = {
    id: number;
    name: string;
    description: string;
    levels: string[];
    archived: boolean;
};

export type CycleCompetency = {
    competency_id: number;
    target: CompetencyTarget;
    target_name: string;
    name: string;
    description: string;
    levels: string[];
};

export type Relation = 'self' | 'manager' | 'peer' | 'subordinate';
/** Whose answers a figure is made of; `colleagues` is peers and subordinates together. */
export type Group = Relation | 'colleagues';
export type ProposalStatus = 'proposed' | 'approved' | 'rejected';

export type Proposal = { id: number; name: string; status: ProposalStatus };

export type TeamProposals = {
    employee_id: number;
    name: string;
    manager: string | null;
    proposals: Proposal[];
};

export type ReviewTask = {
    id: number;
    employee_id: number;
    name: string;
    relation: Relation;
    submitted: boolean;
    started: boolean;
};

export type Answers = {
    ratings: { competency_id: number; score: number | null; comment: string }[];
    summary: string;
};

/** What the reviewed person's manager is shown beside their form. */
export type ReviewedGoals = { status: PlanStatus; progress: string; goals: Goal[] };

/** How many of one person's reviews are in. Counts only. */
export type Completion = {
    employee_id: number;
    name: string;
    own: boolean | null;
    manager: boolean | null;
    peers_sent: number;
    peers: number;
    subordinates_sent: number;
    subordinates: number;
};

/** Low, medium or high: a potential, and the band a score falls in. */
export type Level = 'low' | 'medium' | 'high';

export type ShownGroup = { group: Group; responses: number; score: string | null };

export type CompetencyOutcome = {
    competency_id: number;
    name: string;
    score: string | null;
    groups: { group: Group; score: string }[];
    comments: Written[];
};

/** One person's kept result. Numbers with decimals come as text. */
export type ScoreRow = {
    employee_id: number;
    name: string;
    number: string;
    department: string | null;
    kpi: string | null;
    competency: string | null;
    raw_score: string | null;
    calibrated_score: string | null;
    final_score: string | null;
    /** What the manager gave. */
    potential: Level | null;
    calibrated_potential: Level | null;
    final_potential: Level | null;
    /** From 1 to 9. */
    box_number: number | null;
    revision: number;
    acknowledged_on: string | null;
    groups: ShownGroup[];
};

/** One change of the committee. */
export type Change = {
    by: string;
    made_on: string;
    score_before: string | null;
    score_after: string | null;
    potential_before: Level | null;
    potential_after: Level | null;
    reason: string;
};

export type Written = { group: Group; text: string };

export type Sheet = {
    employee: ScoreRow;
    competencies: CompetencyOutcome[];
    summaries: Written[];
    history: Change[];
    /** What the person answered when acknowledging. */
    response: string | null;
};

/** A person's own published result: no potential, no box, no reasons. */
export type MyResult = {
    final_score: string | null;
    kpi: string | null;
    competency: string | null;
    calibrated: boolean;
    published_on: string | null;
    acknowledged_on: string | null;
    response: string | null;
    groups: ShownGroup[];
    competencies: CompetencyOutcome[];
    summaries: Written[];
};

export type PotentialRow = {
    employee_id: number;
    name: string;
    potential: Level | null;
    /** An earlier manager gave one, which is not shown. */
    given_by_another: boolean;
};

export type CommitteeMember = { employee_id: number; name: string; departments: string[] | null };

export type Distribution = {
    department: string | null;
    scored: number;
    unscored: number;
    average_raw: string | null;
    average_final: string | null;
    low: number;
    medium: number;
    high: number;
};

export type Reports = {
    goals: {
        department: string | null;
        participants: number;
        with_goals: number;
        approved: number;
        progress: string | null;
    }[];
    reviews: {
        department: string | null;
        participants: number;
        self_asked: number;
        self_sent: number;
        manager_asked: number;
        manager_sent: number;
        acknowledged: number;
    }[];
    responses: { relation: Relation; asked: number; sent: number; rate: string | null }[] | null;
    distribution: Distribution[] | null;
    gaps:
        | {
              manager_employee_id: number;
              name: string;
              rated: number;
              average: string;
              from_company: string;
              self_gap: string | null;
          }[]
        | null;
    results: ScoreRow[] | null;
};

export type ActionAgeing = {
    owner_employee_id: number;
    name: string;
    open: number;
    overdue: number;
    oldest_open_days: number | null;
    done: number;
    done_late: number;
};

/** Which of the two the person looking is in a meeting. */
export type Side = 'manager' | 'report';
export type MeetingStatus = 'planned' | 'held' | 'cancelled';
export type ActionStatus = 'open' | 'done' | 'cancelled';
/** Who may read a piece of feedback. `company` is kudos. */
export type Visibility = 'recipient' | 'manager' | 'company';
export type FeedbackTab = 'received' | 'sent' | 'team';

export type Counterpart = PersonOption & { side: Side };

export type ActionItem = {
    id: number;
    meeting_id: number;
    owner_id: number;
    owner: string;
    mine: boolean;
    title: string;
    due_on: string;
    status: ActionStatus;
    done_on: string | null;
    overdue: boolean;
};

export type MeetingRow = {
    id: number;
    with: string;
    side: Side;
    scheduled_on: string;
    scheduled_time: string | null;
    status: MeetingStatus;
    open_actions: number;
};

export type Meeting = {
    id: number;
    side: Side;
    manager: { id: number; name: string };
    report: { id: number; name: string };
    scheduled_on: string;
    scheduled_time: string | null;
    status: MeetingStatus;
    agenda: string;
    shared_notes: string;
    revision: number;
    writable: boolean;
    paired: boolean;
};

export type Feedback = {
    id: number;
    author: string;
    recipient: string;
    visibility: Visibility;
    body: string;
    given_on: string;
    removable: boolean;
};
