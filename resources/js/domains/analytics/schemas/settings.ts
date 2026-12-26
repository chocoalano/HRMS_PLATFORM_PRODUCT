import type { WatchLimits, WatchSettings } from '../types';

/** The least and the most of each number. The server holds the same ones and refuses what is outside them. */
export const LIMITS: WatchLimits = {
    burst_accesses: [10, 200],
    burst_minutes: [1, 60],
    distinct_employees: [10, 500],
    refusals: [2, 20],
    hours_from: [0, 23],
    hours_until: [1, 24],
};

/** What is typed in the form: every number as the text of its field. */
export type WatchDraft = Record<Exclude<keyof WatchSettings, 'weekend_rest'>, string> & { weekend_rest: boolean };

export type WatchProblems = Partial<Record<keyof WatchSettings, string>>;

export function draftOf(settings: WatchSettings): WatchDraft {
    return {
        burst_accesses: String(settings.burst_accesses),
        burst_minutes: String(settings.burst_minutes),
        distinct_employees: String(settings.distinct_employees),
        refusals: String(settings.refusals),
        hours_from: String(settings.hours_from),
        hours_until: String(settings.hours_until),
        weekend_rest: settings.weekend_rest,
    };
}

/** A whole number as typed, or none: a blank, a fraction, or a word is not one. */
export function wholeNumber(text: string): number | null {
    const typed = text.trim();

    return /^\d+$/.test(typed) ? Number(typed) : null;
}

/** What the server would refuse, said beside the field before it is sent. */
export function watchProblems(draft: WatchDraft): WatchProblems {
    const problems: WatchProblems = {};
    for (const field of Object.keys(LIMITS) as (keyof typeof LIMITS)[]) {
        const [low, high] = LIMITS[field];
        const value = wholeNumber(draft[field]);
        if (value === null || value < low || value > high) {
            problems[field] = `Isi angka bulat antara ${low} dan ${high}.`;
        }
    }
    const from = wholeNumber(draft.hours_from);
    const until = wholeNumber(draft.hours_until);
    if (!problems.hours_from && !problems.hours_until && from !== null && until !== null && from >= until) {
        problems.hours_until = 'Jam selesai harus lebih akhir dari jam mulai.';
    }

    return problems;
}

const hour = (value: number) => `${String(value).padStart(2, '0')}:00`;

/** What the numbers say, in a sentence. */
export function watchSentence(settings: WatchSettings): string {
    const weekend = settings.weekend_rest
        ? 'Sabtu dan Minggu di luar jam kerja'
        : 'Sabtu dan Minggu dihitung seperti hari lain';

    return `Lonjakan: ${settings.burst_accesses} baris dalam ${settings.burst_minutes} menit. Cakupan: ${settings.distinct_employees} karyawan berbeda sehari. Penolakan: ${settings.refusals} dalam satu jam. Jam kerja ekspor ${hour(settings.hours_from)} sampai ${hour(settings.hours_until)}; ${weekend}.`;
}
