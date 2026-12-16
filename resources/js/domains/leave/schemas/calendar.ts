import { zonedParts } from '@/shared/lib/format';

import type { CalendarAway } from '../types';

export const relationLabels = { self: 'Anda', manager: 'Atasan', peer: 'Rekan', report: 'Bawahan' };

const monthName = new Intl.DateTimeFormat('id-ID', { month: 'long', year: 'numeric', timeZone: 'UTC' });

/** Three months back to nine ahead, and the one on screen if it lies outside them. */
export function monthOptions(shown: string, now = new Date()): { value: string; label: string }[] {
    const here = zonedParts(now);
    const months = Array.from({ length: 13 }, (_, index) =>
        new Date(Date.UTC(here.year, here.month - 1 - 3 + index, 1)).toISOString().slice(0, 7),
    );
    const listed = months.includes(shown) ? months : [...months, shown].sort();

    return listed.map((value) => ({ value, label: monthName.format(new Date(`${value}-01T00:00:00Z`)) }));
}

const dayAfter = (date: string) => new Date(Date.parse(`${date}T00:00:00Z`) + 86_400_000).toISOString().slice(0, 10);

/** Days in a row of the same leave, told as one. `away` is in date order. */
export function stretches(away: CalendarAway[]): { from: string; to: string; entry: CalendarAway }[] {
    const found: { from: string; to: string; entry: CalendarAway }[] = [];
    for (const entry of away) {
        const last = found.at(-1);
        const follows =
            last &&
            dayAfter(last.to) === entry.date &&
            last.entry.label === entry.label &&
            last.entry.portion === entry.portion &&
            last.entry.pending === entry.pending;
        if (follows) {
            last.to = entry.date;
        } else {
            found.push({ from: entry.date, to: entry.date, entry });
        }
    }

    return found;
}
