import { formatNumber } from '@/shared/lib/format';
import type { FileLessonKind, LessonKind, Limits, QuestionKind, QuizStanding, RuleKind, Standing } from '../types/lms';

export const kindLabels: Record<LessonKind, string> = {
    video: 'Video (MP4)',
    pdf: 'PDF',
    presentation: 'Presentasi',
    link: 'Tautan',
    text: 'Teks',
};

export const ruleLabels: Record<RuleKind, string> = {
    department: 'Departemen',
    branch: 'Cabang',
    position: 'Jabatan',
    new_hire: 'Orientasi karyawan baru',
};

export const sourceLabels: Record<'manual' | 'renewal' | RuleKind, string> = {
    manual: 'Manual',
    renewal: 'Sertifikasi ulang',
    ...ruleLabels,
};

/** The most answers a question offers, as the server holds it. */
export const MAX_OPTIONS = 6;

export const questionKindLabels: Record<QuestionKind, string> = {
    choice: 'Pilihan ganda',
    boolean: 'Benar atau salah',
};

/** Where someone is with a quiz, in one line. */
export function quizSummary(quiz: QuizStanding): string {
    const tried = quiz.used ? `${quiz.used} dari ${quiz.allowed} percobaan` : 'belum dicoba';
    const best = quiz.best === null ? '' : `, nilai terbaik ${quiz.best}%`;

    if (quiz.passed) return `Kuis lulus${best} (${tried})`;
    if (quiz.exhausted) return `Kuis belum lulus, percobaan habis${best}`;

    return `Kuis: ${tried}${best}`;
}

/** Minutes and seconds left, as a clock shows them. */
export function formatClock(seconds: number): string {
    const left = Math.max(0, Math.floor(seconds));

    return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;
}

export const standingLabels: Record<Standing, string> = {
    not_started: 'Belum mulai',
    in_progress: 'Sedang berjalan',
    done: 'Selesai',
    overdue: 'Terlambat',
};

export function options<K extends string>(labels: Record<K, string>): { value: K; label: string }[] {
    return (Object.keys(labels) as K[]).map((value) => ({ value, label: labels[value] }));
}

/** What the file chooser offers. The server reads the contents whatever the name says. */
export const fileAccept: Record<FileLessonKind, string> = {
    video: 'video/mp4,.mp4',
    pdf: 'application/pdf,.pdf',
    presentation: '.pptx,.odp',
};

export function hasFile(kind: LessonKind): kind is FileLessonKind {
    return kind === 'video' || kind === 'pdf' || kind === 'presentation';
}

export function formatBytes(bytes: number): string {
    if (bytes >= 1024 * 1024) return `${formatNumber(bytes / (1024 * 1024), { maximumFractionDigits: 1 })} MB`;

    return `${formatNumber(Math.max(1, Math.round(bytes / 1024)))} KB`;
}

export function fileHint(kind: FileLessonKind, limits: Limits): string {
    const most = `paling besar ${formatBytes(limits[kind])}`;
    const hints: Record<FileLessonKind, string> = {
        video: `MP4 (H.264), ${most}.`,
        pdf: `PDF, ${most}.`,
        presentation: `PPTX atau ODP tanpa makro, ${most}. PPT lama belum didukung.`,
    };

    return hints[kind];
}

/** Said before anything is sent, so nobody waits out an upload that would be refused. */
export function fileProblem(kind: FileLessonKind, file: File | null, limits: Limits): string | undefined {
    if (!file) return 'Pilih berkas materinya.';
    if (file.size > limits[kind])
        return `Berkas ${formatBytes(file.size)} melebihi batas ${formatBytes(limits[kind])}.`;

    return undefined;
}

/** What moving those who have not finished does to them, said before it is done. */
export function moveWarning(count: number, version: number): string {
    return (
        `${count} peserta yang belum selesai akan dipindahkan ke versi ${version}. ` +
        'Mereka mengulang dari awal pada versi baru: kemajuan dan percobaan kuis di versi lama disimpan sebagai riwayat ' +
        'saja, dan kuis yang sedang dikerjakan ditutup. Tenggat tidak berubah.'
    );
}

export function formatDuration(seconds: number): string {
    if (seconds <= 0) return 'belum ada';
    if (seconds < 60) return 'kurang dari 1 menit';
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) return `${formatNumber(minutes)} menit`;
    const rest = minutes % 60;

    return rest ? `${formatNumber(Math.floor(minutes / 60))} jam ${rest} menit` : `${formatNumber(minutes / 60)} jam`;
}

/** Only a web address becomes a link, whatever the data says. */
export function webLink(url: string | null): string | null {
    return url && /^https?:\/\//i.test(url) ? url : null;
}

export function percent(done: number, total: number): number {
    return total > 0 ? Math.round((Math.min(done, total) / total) * 100) : 0;
}
