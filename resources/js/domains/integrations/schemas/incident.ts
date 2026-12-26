import type { Incident, IncidentStep } from '../types';
import { severityMeanings } from './labels';

export const NOTE_MAX = 500;
export const TITLE_MAX = 200;
export const TARGET_MAX_MINUTES = 525_600;

/** The steps still ahead of an incident, in the order they are taken. */
export function availableSteps(incident: Pick<Incident, 'status'>): IncidentStep[] {
    switch (incident.status) {
        case 'open':
            return ['acknowledge', 'mitigate', 'resolve'];
        case 'acknowledged':
            return ['mitigate', 'resolve'];
        case 'mitigated':
            return ['resolve'];
        default:
            return [];
    }
}

/** The note of holding the trouble back or ending it: what was done, and it is not left out. */
export function noteProblem(note: string): string | null {
    const typed = note.trim();
    if (typed === '') return 'Isi catatannya.';

    return typed.length > NOTE_MAX ? `Catatan paling banyak ${NOTE_MAX} karakter.` : null;
}

export type OpenDraft = { title: string; reference_kind: string; reference_id: string };

export function openProblems(draft: OpenDraft): Partial<Record<keyof OpenDraft, string>> {
    const problems: Partial<Record<keyof OpenDraft, string>> = {};
    const title = draft.title.trim();
    if (title === '') problems.title = 'Isi judul insiden.';
    else if (title.length > TITLE_MAX) problems.title = `Judul paling banyak ${TITLE_MAX} karakter.`;
    if (draft.reference_kind !== '' && draft.reference_id.trim() === '')
        problems.reference_id = 'Isi nomor rujukannya.';
    if (draft.reference_kind === '' && draft.reference_id.trim() !== '')
        problems.reference_kind = 'Pilih jenis rujukannya.';

    return problems;
}

/** A target is a whole number of minutes up to a year, or nothing at all. */
export function minutesProblem(minutes: string): string | null {
    const typed = minutes.trim();
    if (typed === '') return null;
    const value = Number(typed);

    return Number.isInteger(value) && value >= 1 && value <= TARGET_MAX_MINUTES
        ? null
        : 'Isi menit antara 1 dan 525.600, atau kosongkan.';
}

/** The line of the guide that says what each severity means, from the one table. It says nothing of time: targets are the client's. */
export const severityGuide = `Pilih tingkat menurut dampaknya: ${(
    Object.keys(severityMeanings) as (keyof typeof severityMeanings)[]
)
    .map((severity) => `${severity} ${severityMeanings[severity].toLowerCase()}`)
    .join('; ')}.`;
