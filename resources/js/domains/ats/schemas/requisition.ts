/**
 * The form of a requisition: what it starts with, and what can be told before sending it. The server
 * checks everything again.
 */
import { formatRupiah } from '@/shared/lib/format';
import type { Draft, Requisition } from '../types/requisition';

export const MAX_HEADCOUNT = 1000;
const MAX_SALARY = 10_000_000_000;

export function draftOf(found?: Requisition): Draft {
    return {
        title: found?.title ?? '',
        department_id: found?.department_id ? String(found.department_id) : '',
        position_title: found?.position_title ?? '',
        headcount: found ? String(found.headcount) : '1',
        reason: found?.reason ?? '',
        reason_note: found?.reason_note ?? '',
        salary_min: found ? String(found.salary_min) : '',
        salary_max: found ? String(found.salary_max) : '',
        target_date: found?.target_date ?? '',
    };
}

/** A whole number typed with or without thousands dots, or `null` when it is none. */
export function wholeOf(typed: string): number | null {
    const text = typed.trim().replace(/\./g, '');

    return /^\d+$/.test(text) ? Number(text) : null;
}

/** What a typed salary reads as, to show under the field; nothing while it is no number. */
export function rupiahHint(typed: string): string | undefined {
    const amount = wholeOf(typed);

    return amount ? formatRupiah(amount) : undefined;
}

/** What is wrong with a salary range, in the server's words. */
export function rangeProblem(min: string, max: string): string | null {
    const low = wholeOf(min);
    const high = wholeOf(max);
    if (low === null || high === null) return null;
    const sound = low >= 1 && high >= low && high <= MAX_SALARY;

    return sound ? null : 'Rentang gaji harus lebih dari nol, dan gaji tertinggi tidak di bawah gaji terendah.';
}

/** The problems that need no server to see, by field. `today` is the company's date. */
export function draftProblems(draft: Draft, today: string): Partial<Record<keyof Draft, string>> {
    const problems: Partial<Record<keyof Draft, string>> = {};
    if (!draft.title.trim()) problems.title = 'Isi judul permintaannya.';
    if (!draft.position_title.trim()) problems.position_title = 'Isi nama posisinya.';
    const headcount = wholeOf(draft.headcount);
    if (headcount === null || headcount < 1 || headcount > MAX_HEADCOUNT) {
        problems.headcount = `Jumlah orang antara 1 dan ${MAX_HEADCOUNT}.`;
    }
    if (!draft.reason) problems.reason = 'Pilih alasannya.';
    if (draft.reason === 'other' && !draft.reason_note.trim()) {
        problems.reason_note = 'Jelaskan alasannya, paling banyak 1000 karakter.';
    }
    if (wholeOf(draft.salary_min) === null) problems.salary_min = 'Isi gaji terendah, angka bulat.';
    if (wholeOf(draft.salary_max) === null) problems.salary_max = 'Isi gaji tertinggi, angka bulat.';
    const range = rangeProblem(draft.salary_min, draft.salary_max);
    if (range) problems.salary_max = range;
    if (!draft.target_date) problems.target_date = 'Isi tanggal targetnya.';
    else if (draft.target_date < today) problems.target_date = 'Tanggal target tidak boleh sudah lewat.';

    return problems;
}

/** What is sent: the numbers without dots, and no department rather than an empty one. */
export function payloadOf(draft: Draft) {
    return {
        ...draft,
        department_id: draft.department_id || null,
        headcount: String(wholeOf(draft.headcount) ?? draft.headcount),
        salary_min: String(wholeOf(draft.salary_min) ?? draft.salary_min),
        salary_max: String(wholeOf(draft.salary_max) ?? draft.salary_max),
    };
}

/** The key one form is sent with, so that sending it twice makes one requisition. */
export function newKey(random: () => string = () => crypto.randomUUID()): string {
    return random();
}
