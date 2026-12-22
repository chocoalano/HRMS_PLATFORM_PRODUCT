import { formatDate, typedNumber } from '@/shared/lib/format';
import type {
    Answers,
    Cadence,
    CompetencyTarget,
    Cycle,
    CycleSettings,
    CycleStatus,
    Direction,
    Goal,
    GoalKind,
    GoalLevel,
    Group,
    Level,
    Measure,
    Member,
    PlanStatus,
    ProposalStatus,
    Relation,
    ScopeKind,
    ScoreRow,
    ActionStatus,
    MeetingStatus,
    Visibility,
} from '../types/performance';

export const cycleStatusLabels: Record<CycleStatus, string> = {
    draft: 'Draf',
    goal_setting: 'Penyusunan target',
    in_progress: 'Berjalan',
    review: 'Penilaian',
    calibration: 'Kalibrasi',
    published: 'Terbit',
    closed: 'Ditutup',
};

export const planStatusLabels: Record<PlanStatus, string> = {
    draft: 'Draf',
    submitted: 'Menunggu persetujuan',
    approved: 'Disetujui',
    returned: 'Dikembalikan',
};

export const planVariant = (status: PlanStatus) =>
    ({ draft: 'outline', submitted: 'secondary', approved: 'default', returned: 'destructive' })[status] as
        | 'outline'
        | 'secondary'
        | 'default'
        | 'destructive';

export const cadenceLabels: Record<Cadence, string> = {
    weekly: 'Setiap minggu',
    biweekly: 'Setiap dua minggu',
    monthly: 'Setiap bulan',
};

export const scopeLabels: Record<ScopeKind, string> = {
    all: 'Semua karyawan',
    departments: 'Departemen tertentu',
    branches: 'Cabang tertentu',
};

export const levelLabels: Record<GoalLevel, string> = {
    company: 'Perusahaan',
    department: 'Departemen',
    individual: 'Pribadi',
};

export const kindLabels: Record<GoalKind, string> = {
    kpi: 'KPI (satu ukuran)',
    okr: 'OKR (objektif dengan hasil kunci)',
};

export const directionLabels: Record<Direction, string> = {
    maximize: 'Makin besar makin baik',
    minimize: 'Makin kecil makin baik',
    binary: 'Selesai atau belum',
};

export const targetLabels: Record<CompetencyTarget, string> = {
    all: 'Semua peserta',
    department: 'Satu departemen',
    position: 'Satu jabatan',
};

export const options = <T extends string>(labels: Record<T, string>) =>
    (Object.entries(labels) as [T, string][]).map(([value, label]) => ({ value, label }));

/** What the next button on a cycle does; nothing once it is closed. */
export function nextStep(status: CycleStatus) {
    if (status === 'draft') {
        return {
            status: 'goal_setting' as const,
            label: 'Buka penyusunan target',
            consequence:
                'Peserta diambil sesuai cakupan, pengaturan dikunci, dan setiap peserta diberi tahu untuk menyusun target.',
        };
    }
    if (status === 'goal_setting') {
        return {
            status: 'in_progress' as const,
            label: 'Mulai masa berjalan',
            consequence: 'Peserta yang targetnya disetujui mulai mengisi check-in.',
        };
    }
    if (status === 'in_progress') {
        return {
            status: 'review' as const,
            label: 'Buka penilaian',
            consequence:
                'Penilai ditetapkan dari struktur pelaporan hari ini dan rekan yang sudah disetujui, lalu tidak bisa dikurangi. Target yang belum disetujui tidak ikut dinilai.',
        };
    }
    if (status === 'review') {
        return {
            status: 'calibration' as const,
            label: 'Tutup penilaian',
            consequence:
                'Penilaian yang belum dikirim tidak dihitung dan drafnya dihapus. Skor disimpan seperti saat ini, lalu komite bisa mengalibrasi.',
        };
    }
    if (status === 'calibration') {
        return {
            status: 'published' as const,
            label: 'Terbitkan hasil',
            consequence:
                'Setiap peserta bisa melihat hasilnya dan diminta mengakuinya. Sesudah terbit, kalibrasi dan komite tidak bisa diubah.',
        };
    }
    if (status === 'published') {
        return {
            status: 'closed' as const,
            label: 'Tutup siklus',
            consequence: 'Siklus selesai. Hasil tetap bisa dibaca.',
        };
    }

    return null;
}

/** How many are named before the rest are only counted. */
const NAMED = 10;

/**
 * Who gets no final score if reviews open now, as the server scores: goals nobody approved are not
 * measured, and a part that carries weight and is missing leaves no score. `null` when nobody.
 */
export function unscored(members: Member[], settings: CycleSettings): string | null {
    const waiting =
        settings.kpi_weight > 0
            ? members.filter((one) => !one.has_left && (one.plan_status !== 'approved' || one.goals === 0))
            : [];
    if (!waiting.length) {
        return null;
    }
    const names = waiting
        .slice(0, NAMED)
        .map((one) => one.name)
        .join(', ');
    const rest = waiting.length > NAMED ? `, dan ${waiting.length - NAMED} lainnya` : '';

    return `${waiting.length} peserta belum punya target yang disetujui: ${names}${rest}. Mereka tidak akan mendapat nilai akhir.`;
}

/** A number as the server writes it, shown the Indonesian way. */
export function number(value: string | number): string {
    const [whole, fraction] = String(value).split('.');
    const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, '.');

    return fraction ? `${grouped},${fraction}` : grouped;
}

export const percent = (value: string) => `${number(value)}%`;

/** A mean or a rate, to one decimal. */
export const shortPercent = (value: string) => percent(String(Math.round(Number(value) * 10) / 10));

/** How full a bar is, from 0 to 100. */
export const bar = (value: string) => Math.min(100, Math.max(0, Number(value) || 0));

export function measureSentence(measure: Measure): string {
    if (measure.direction === 'binary') {
        const done = measure.actual === null ? 'belum diisi' : measure.actual === '1' ? 'selesai' : 'belum selesai';

        return `Ya/tidak · ${done}`;
    }
    const unit = measure.unit ? ` ${measure.unit}` : '';
    const goal = `${measure.direction === 'minimize' ? 'maksimal' : 'target'} ${number(measure.target)}${unit}`;

    return measure.actual === null ? `${goal} · belum diisi` : `${goal} · tercatat ${number(measure.actual)}${unit}`;
}

/** A number typed the Indonesian way, as the server reads it. */
export const typed = (value: string) => typedNumber(value) ?? value.trim();

export const isNumber = (value: string) => /^\d{1,13}(\.\d{1,4})?$/.test(typedNumber(value) ?? '');

/** How the server will read a number with a dot in it, to show under its field. */
export function readAs(value: string): string | undefined {
    return value.includes('.') && isNumber(value) ? `Dibaca ${number(typed(value))}.` : undefined;
}

export type MeasureDraft = {
    id: number | null;
    title: string;
    direction: Direction;
    target: string;
    unit: string;
};

export const blankMeasure = (): MeasureDraft => ({
    id: null,
    title: '',
    direction: 'maximize',
    target: '',
    unit: '',
});

export type GoalDraft = {
    kind: GoalKind;
    title: string;
    description: string;
    weight: string;
    parent_id: string;
    department: string;
    measures: MeasureDraft[];
};

export function goalDraft(goal: Goal | null): GoalDraft {
    if (!goal) {
        return {
            kind: 'kpi',
            title: '',
            description: '',
            weight: '',
            parent_id: '',
            department: '',
            measures: [blankMeasure()],
        };
    }

    return {
        kind: goal.kind,
        title: goal.title,
        description: goal.description,
        weight: goal.weight ? String(goal.weight) : '',
        parent_id: goal.parent_id === null ? '' : String(goal.parent_id),
        department: goal.department ?? '',
        measures: goal.measures.map((one) => ({
            id: one.id,
            title: one.title,
            direction: one.direction,
            target: one.direction === 'binary' ? '' : one.target.replace('.', ','),
            unit: one.unit,
        })),
    };
}

/** What stops a goal from being sent, by field. */
export function goalProblems(draft: GoalDraft, level: GoalLevel): Record<string, string> {
    const problems: Record<string, string> = {};
    if (!draft.title.trim()) problems.title = 'Isi judul targetnya.';
    if (level === 'individual') {
        const weight = Number(draft.weight);
        if (!Number.isInteger(weight) || weight < 1 || weight > 100) problems.weight = 'Bobot antara 1 dan 100.';
    }
    if (level === 'department' && !draft.department) problems.department = 'Pilih departemennya.';
    const measures = draft.kind === 'kpi' ? draft.measures.slice(0, 1) : draft.measures;
    for (const measure of measures) {
        if (draft.kind === 'okr' && !measure.title.trim()) problems.measures = 'Isi nama setiap hasil kunci.';
        else if (measure.direction !== 'binary' && (!isNumber(measure.target) || !Number(typed(measure.target))))
            problems.measures = 'Isi target dengan angka lebih dari nol.';
    }

    return problems;
}

/** The goal as the server reads it. */
export function goalPayload(draft: GoalDraft, level: GoalLevel) {
    const measures = draft.kind === 'kpi' ? draft.measures.slice(0, 1) : draft.measures;

    return {
        kind: draft.kind,
        title: draft.title,
        description: draft.description,
        weight: level === 'individual' ? Number(draft.weight) : 0,
        parent_id: draft.parent_id ? Number(draft.parent_id) : null,
        measures: measures.map((one) => ({
            id: one.id,
            title: draft.kind === 'kpi' ? draft.title : one.title,
            direction: one.direction,
            target: one.direction === 'binary' ? null : typed(one.target),
            unit: one.direction === 'binary' ? '' : one.unit,
        })),
    };
}

export type CycleDraft = {
    name: string;
    starts_on: string;
    ends_on: string;
    join_until: string;
    scope_kind: ScopeKind;
    scope_names: string[];
    cadence: Cadence;
    kpi_weight: string;
    competency_weight: string;
    scale_labels: string[];
    manager_weight: string;
    self_weight: string;
    peer_weight: string;
    subordinate_weight: string;
    anonymity_threshold: string;
    achievement_cap: string;
};

export function cycleDraft(cycle: Cycle | null, defaults: CycleSettings): CycleDraft {
    const settings = cycle?.settings ?? defaults;

    return {
        name: cycle?.name ?? '',
        starts_on: cycle?.starts_on ?? '',
        ends_on: cycle?.ends_on ?? '',
        join_until: cycle?.join_until ?? '',
        scope_kind: cycle?.scope_kind ?? 'all',
        scope_names: [...(cycle?.scope_names ?? [])],
        cadence: cycle?.cadence ?? 'biweekly',
        kpi_weight: String(settings.kpi_weight),
        competency_weight: String(settings.competency_weight),
        scale_labels: [...settings.scale_labels],
        manager_weight: String(settings.relation_weights.manager),
        self_weight: String(settings.relation_weights.self_assessment),
        peer_weight: String(settings.relation_weights.peer),
        subordinate_weight: String(settings.relation_weights.subordinate),
        anonymity_threshold: String(settings.anonymity_threshold),
        achievement_cap: String(settings.achievement_cap),
    };
}

export function cycleProblems(draft: CycleDraft): Record<string, string> {
    const problems: Record<string, string> = {};
    if (!draft.name.trim()) problems.name = 'Isi nama siklusnya.';
    if (!draft.starts_on) problems.starts_on = 'Pilih tanggal mulainya.';
    if (!draft.ends_on) problems.ends_on = 'Pilih tanggal selesainya.';
    else if (draft.starts_on && draft.ends_on <= draft.starts_on)
        problems.ends_on = 'Tanggal selesai harus sesudah tanggal mulai.';
    if (!draft.join_until) problems.join_until = 'Pilih batas tanggal masuk.';
    else if (draft.ends_on && draft.join_until > draft.ends_on)
        problems.join_until = 'Batas tanggal masuk tidak boleh sesudah siklus selesai.';
    if (draft.scope_kind !== 'all' && !draft.scope_names.length) problems.scope_names = 'Pilih sekurangnya satu.';
    if (Number(draft.kpi_weight) + Number(draft.competency_weight) !== 100)
        problems.kpi_weight = 'Bobot KPI dan kompetensi harus berjumlah 100.';
    const relations = [draft.manager_weight, draft.self_weight, draft.peer_weight, draft.subordinate_weight];
    if (relations.reduce((sum, one) => sum + Number(one), 0) !== 100)
        problems.manager_weight = 'Keempat bobot penilai harus berjumlah 100.';

    return problems;
}

export function cyclePayload(draft: CycleDraft) {
    return {
        ...draft,
        scope_names: draft.scope_kind === 'all' ? [] : draft.scope_names,
        kpi_weight: Number(draft.kpi_weight),
        competency_weight: Number(draft.competency_weight),
        manager_weight: Number(draft.manager_weight),
        self_weight: Number(draft.self_weight),
        peer_weight: Number(draft.peer_weight),
        subordinate_weight: Number(draft.subordinate_weight),
        anonymity_threshold: Number(draft.anonymity_threshold),
        achievement_cap: Number(draft.achievement_cap),
    };
}

export const relationLabels: Record<Relation, string> = {
    self: 'Diri sendiri',
    manager: 'Atasan',
    peer: 'Rekan',
    subordinate: 'Bawahan',
};

export const groupLabels: Record<Group, string> = { ...relationLabels, colleagues: 'Rekan dan bawahan' };

export const proposalStatusLabels: Record<ProposalStatus, string> = {
    proposed: 'Menunggu',
    approved: 'Disetujui',
    rejected: 'Ditolak',
};

/** Whether what this reviewer writes is kept without their name. */
export const anonymous = (relation: Relation) => relation === 'peer' || relation === 'subordinate';

export type ReviewDraft = {
    ratings: { competency_id: number; score: string; comment: string }[];
    summary: string;
};

/** The form of one review: a row for each competency, filled with what was kept. */
export function reviewDraft(competencies: { competency_id: number }[], answers: Answers | null): ReviewDraft {
    return {
        ratings: competencies.map(({ competency_id }) => {
            const kept = answers?.ratings.find((one) => one.competency_id === competency_id);

            return { competency_id, score: kept?.score ? String(kept.score) : '', comment: kept?.comment ?? '' };
        }),
        summary: answers?.summary ?? '',
    };
}

/** What stops a review from being sent. A draft may be kept at any point. */
export function reviewProblem(draft: ReviewDraft): string {
    if (draft.ratings.some((one) => !one.score)) return 'Beri nilai pada setiap kompetensi sebelum mengirim.';
    if (!draft.ratings.length && !draft.summary.trim()) return 'Isi catatan sebelum mengirim.';

    return '';
}

export const reviewPayload = (draft: ReviewDraft) => ({
    answers: draft.ratings.map((one) => ({
        competency_id: one.competency_id,
        score: one.score ? Number(one.score) : null,
        comment: one.comment,
    })),
    summary: draft.summary,
});

/** A score from 1 to 5, or that there is none. */
export const score = (value: string | null) => (value === null ? 'belum ada' : number(value));

export const meetingStatusLabels: Record<MeetingStatus, string> = {
    planned: 'Terjadwal',
    held: 'Sudah berlangsung',
    cancelled: 'Dibatalkan',
};

export const actionStatusLabels: Record<ActionStatus, string> = {
    open: 'Berjalan',
    done: 'Selesai',
    cancelled: 'Dibatalkan',
};

/** Who may read each class, said before anything is written. */
export const visibilityChoices: { value: Visibility; label: string; hint: string }[] = [
    {
        value: 'recipient',
        label: 'Hanya penerima',
        hint: 'Hanya Anda dan dia. Atasannya dan HR tidak bisa membaca.',
    },
    {
        value: 'manager',
        label: 'Penerima dan atasannya',
        hint: 'Juga dibaca siapa pun yang menjadi atasannya. HR tidak bisa membaca.',
    },
    { value: 'company', label: 'Kudos untuk semua', hint: 'Tampil di dinding kudos, dibaca seluruh perusahaan.' },
];

export const visibilityLabels: Record<Visibility, string> = {
    recipient: 'Hanya penerima',
    manager: 'Penerima dan atasan',
    company: 'Kudos',
};

/** A day and, when one was set, the hour. */
export const meetingDay = (day: string, time: string | null) =>
    time ? `${formatDate(day)}, ${time}` : formatDate(day);

export const validTime = (typed: string) => !typed.trim() || /^([01]\d|2[0-3])[:.][0-5]\d$/.test(typed.trim());

export type MeetingDraft = { with_employee_id: string; scheduled_on: string; scheduled_time: string; agenda: string };

export function meetingProblems(draft: MeetingDraft): Record<string, string> {
    const problems: Record<string, string> = {};
    if (!draft.with_employee_id) problems.with_employee_id = 'Pilih orangnya.';
    if (!draft.scheduled_on) problems.scheduled_on = 'Isi tanggalnya.';
    if (!validTime(draft.scheduled_time)) problems.scheduled_time = 'Jam ditulis seperti 09:30.';

    return problems;
}

export type ActionDraft = { owner_employee_id: string; action_text: string; due_on: string };

export function actionProblems(draft: ActionDraft): Record<string, string> {
    const problems: Record<string, string> = {};
    if (!draft.action_text.trim()) problems.action_text = 'Tulis apa yang perlu dikerjakan.';
    if (!draft.owner_employee_id) problems.owner_employee_id = 'Pilih pemiliknya.';
    if (!draft.due_on) problems.due_on = 'Isi tenggatnya.';

    return problems;
}

export type FeedbackDraft = { recipient_id: number | null; visibility: Visibility; feedback_text: string };

export function feedbackProblems(draft: FeedbackDraft): Record<string, string> {
    const problems: Record<string, string> = {};
    if (!draft.recipient_id) problems.recipient_id = 'Pilih orangnya.';
    if (!draft.feedback_text.trim()) problems.feedback_text = 'Tulis isinya.';

    return problems;
}

export const potentialLabels: Record<Level, string> = { low: 'Rendah', medium: 'Sedang', high: 'Tinggi' };

/** The nine boxes by number: across by performance, up by potential. Keep in step with the server. */
export const boxNames = [
    'Perlu pembinaan',
    'Pekerja andal',
    'Ahli di bidangnya',
    'Belum konsisten',
    'Pemain inti',
    'Berkinerja tinggi',
    'Teka-teki',
    'Calon bintang',
    'Bintang',
];

export const boxName = (box: number | null) => (box === null ? 'belum dipetakan' : boxNames[box - 1]);

/** As the grid is read: the highest potential on top, performance rising to the right. */
export const boxOrder = [7, 8, 9, 4, 5, 6, 1, 2, 3];

/** What a box stands for, in words. */
export function boxMeaning(box: number) {
    const performance = ['rendah', 'sedang', 'tinggi'][(box - 1) % 3];
    const potential = ['rendah', 'sedang', 'tinggi'][Math.floor((box - 1) / 3)];

    return `Kinerja ${performance}, potensi ${potential}`;
}

export const bandHint = 'Kinerja rendah: skor di bawah 2,5. Sedang: 2,5 sampai di bawah 3,5. Tinggi: 3,5 ke atas.';

export type CalibrationDraft = { score: string; potential: string; calibration_reason: string };

/** The form of one person, filled with what the committee has decided so far. */
export const calibrationDraft = (row: ScoreRow): CalibrationDraft => ({
    score: row.calibrated_score?.replace('.', ',') ?? '',
    potential: row.calibrated_potential ?? '',
    calibration_reason: '',
});

export function calibrationProblems(draft: CalibrationDraft): Record<string, string> {
    const problems: Record<string, string> = {};
    const typedScore = draft.score.trim();
    if (typedScore) {
        const value = Number(typedScore.replace(',', '.'));
        if (!isNumber(typedScore) || value < 1 || value > 5) problems.score = 'Skor antara 1 dan 5.';
    }
    if (!draft.calibration_reason.trim()) problems.calibration_reason = 'Tulis alasan perubahannya.';

    return problems;
}

export const calibrationPayload = (draft: CalibrationDraft, revision: number) => ({
    score: draft.score.trim() ? draft.score.trim().replace(',', '.') : null,
    potential: draft.potential || null,
    calibration_reason: draft.calibration_reason,
    revision,
});
