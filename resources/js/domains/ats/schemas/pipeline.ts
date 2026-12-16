/**
 * Labels of the pipeline and what can be told about its forms before sending them. The server checks
 * everything again.
 */
import type {
    Applied,
    ApplicationStatus,
    Card,
    Criterion,
    HistoryEntry,
    InterviewDraft,
    Opening,
    Panelist,
    Stage,
} from '../types/pipeline';
import type { RequisitionStatus } from '../types/requisition';

export const applicationStatusLabels: Record<ApplicationStatus, string> = {
    active: 'Berproses',
    hired: 'Terpilih',
    rejected: 'Ditolak',
    withdrawn: 'Mundur',
};

export function applicationStatusVariant(status: ApplicationStatus): 'default' | 'outline' | 'destructive' {
    if (status === 'rejected') return 'destructive';

    return status === 'hired' ? 'default' : 'outline';
}

/** One line of an application's history. */
export function historySentence(entry: HistoryEntry): string {
    switch (entry.event) {
        case 'added':
            return `Dimasukkan ke tahap ${entry.to}`;
        case 'reapplied':
            return `Diproses lagi di tahap ${entry.to}`;
        case 'withdrawn':
            return `Mundur dari proses di tahap ${entry.to}`;
        case 'merged':
            return `Digabung dengan catatan lain, sekarang di tahap ${entry.to}`;
        default:
            return entry.from ? `${entry.from} ke ${entry.to}` : `Dipindahkan ke ${entry.to}`;
    }
}

export function daysInStage(days: number): string {
    return days <= 0 ? 'Masuk tahap ini hari ini' : `${days} hari di tahap ini`;
}

/** Whether the candidate is still being considered. */
export const stillRuns = (status: ApplicationStatus) => status === 'active' || status === 'hired';

/** Why the board takes less than it usually does, or nothing while the requisition is open. */
export function pipelineNotice(status: RequisitionStatus, running: number): string | null {
    if (status === 'open') return null;
    if (status === 'on_hold') {
        return 'Lowongan ditahan: tidak menerima kandidat, dan kartu tidak bisa dipindahkan sampai dilanjutkan.';
    }
    if (status === 'filled' || status === 'closed') {
        const what = status === 'filled' ? 'Lowongan sudah terpenuhi.' : 'Lowongan sudah ditutup.';

        return running
            ? `${what} Tolak atau catat mundur lamaran yang masih berjalan agar masa simpan datanya mulai dihitung.`
            : what;
    }

    return 'Lowongan ini belum dibuka.';
}

/** The openings the candidate is not already being considered for. */
export function openingsFor(openings: Opening[], applications: Applied[]): Opening[] {
    const running = new Set(applications.filter((one) => stillRuns(one.status)).map((one) => one.requisition_id));

    return openings.filter((one) => !running.has(one.id));
}

export const openingLabel = (one: Opening) => `${one.number} · ${one.title} (${one.position_title})`;

/** The cards on each stage, in the order of the stages. Those who withdrew are kept apart. */
export function columns(stages: Stage[], cards: Card[]) {
    return stages.map((stage) => ({
        stage,
        cards: cards.filter((card) => card.stage_id === stage.id && card.status !== 'withdrawn'),
    }));
}

/** The stages an application may be sent to from its menu. */
export function targets(
    stages: Stage[],
    card: { stage_id: number; status: ApplicationStatus },
    allowed: { forward: boolean; end: boolean },
): Stage[] {
    return stages.filter((stage) => {
        if (stage.id === card.stage_id && card.status !== 'withdrawn') return false;
        if (stage.kind !== 'rejected') return allowed.forward;

        return allowed.end && card.status !== 'withdrawn';
    });
}

/** The ids of the stages that may be reordered, with one of them moved a step. */
export function reordered(stages: Stage[], id: number, step: -1 | 1): number[] | null {
    const ids = stages.filter((stage) => stage.kind === 'active').map((stage) => stage.id);
    const at = ids.indexOf(id);
    const to = at + step;
    if (at < 0 || to < 0 || to >= ids.length) return null;
    [ids[at], ids[to]] = [ids[to], ids[at]];

    return ids;
}

export const defaultCriteria = (): Criterion[] => [
    { name: 'Kompetensi teknis', weight: 40 },
    { name: 'Komunikasi', weight: 30 },
    { name: 'Kecocokan budaya kerja', weight: 30 },
];

export const scoreChoices = [
    { value: 1, label: '1 - Sangat kurang' },
    { value: 2, label: '2 - Kurang' },
    { value: 3, label: '3 - Cukup' },
    { value: 4, label: '4 - Baik' },
    { value: 5, label: '5 - Sangat baik' },
];

/** `09:00` or `9.00` as minutes from midnight. */
export function minutesOf(typed: string): number | null {
    const found = /^(\d{1,2})[:.](\d{2})$/.exec(typed.trim());
    if (!found) return null;
    const [hours, minutes] = [Number(found[1]), Number(found[2])];

    return hours < 24 && minutes < 60 ? hours * 60 + minutes : null;
}

type InterviewProblems = Partial<Record<keyof InterviewDraft, string>>;

export function interviewProblems(draft: InterviewDraft): InterviewProblems {
    const problems: InterviewProblems = {};
    if (!draft.date) problems.date = 'Isi tanggal wawancara.';
    const [starts, ends] = [minutesOf(draft.starts), minutesOf(draft.ends)];
    if (starts === null) problems.starts = 'Isi jam mulai, contoh 09:00.';
    if (ends === null) problems.ends = 'Isi jam selesai, contoh 10:00.';
    else if (starts !== null && ends <= starts) problems.ends = 'Jam selesai harus setelah jam mulai.';
    if (!draft.place.trim()) problems.place = 'Isi tempat atau tautan rapat.';
    const names = draft.criteria.map((one) => one.name.trim().toLowerCase());
    const sound = draft.criteria.every(
        (one) => one.name.trim() && Number.isInteger(one.weight) && one.weight >= 1 && one.weight <= 100,
    );
    if (!draft.criteria.length || draft.criteria.length > 10 || !sound || new Set(names).size !== names.length) {
        problems.criteria = 'Isi 1 sampai 10 kriteria dengan nama berbeda dan bobot 1 sampai 100.';
    }
    if (!draft.interviewers.length || draft.interviewers.length > 10) {
        problems.interviewers = 'Pilih 1 sampai 10 pewawancara.';
    }

    return problems;
}

/** The names of those chosen who cannot hand in a scorecard yet. */
export function cannotScore(panel: Panelist[], chosen: number[]): string[] {
    return panel.filter((one) => chosen.includes(one.id) && !one.can_score).map((one) => one.name);
}
