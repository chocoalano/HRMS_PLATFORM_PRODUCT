/** What the pages of the trail work out for themselves, so that it can be said and tested without a page. */
import { formatDayOf, todayInZone } from '@/shared/lib/format';
import { roleLabels } from '@/shared/lib/labels';

import { analyticsRoutes } from '../api/routes';
import type {
    AuditCan,
    Finding,
    HoldDraft,
    HoldScope,
    PrivilegeRoute,
    RetentionLimits,
    TrailEntry,
    TrailFilters,
} from '../types';

/** The most a reason or a note may say; the server keeps the same measure. */
export const TEXT_LIMIT = 500;

export function emptyFilters(): TrailFilters {
    return { actor: '', action: '', category: '', object: '', from: '', until: '', correlation_id: '' };
}

/** What goes in the address of the trail: what was filled in, trimmed, and the cursor when there is one. */
export function filterAddress(filters: TrailFilters, before?: number | null): Record<string, string | number> {
    const address: Record<string, string | number> = {};
    for (const [name, value] of Object.entries(filters)) {
        const text = value.trim();
        if (text !== '') {
            address[name] = text;
        }
    }
    if (before !== undefined && before !== null) {
        address.before = before;
    }

    return address;
}

export type RowAction = 'correct' | 'hold_object' | 'hold_actor';

/**
 * What may be done about a row. A row is never edited and never removed: a correction is another row
 * beside it, and a hold keeps rows out of the count of what could be let go. Only whoever keeps the
 * trail is offered either.
 */
export function rowActions(entry: TrailEntry, can: AuditCan): RowAction[] {
    if (!can.manage) {
        return [];
    }
    const actions: RowAction[] = ['correct'];
    if (entry.subject?.kind && entry.subject.id !== null) {
        actions.push('hold_object');
    }
    if (entry.actor) {
        actions.push('hold_actor');
    }

    return actions;
}

const length = (text: string) => Array.from(text).length;

export function reasonProblem(reason: string): string | null {
    const text = reason.trim();
    if (text === '') {
        return 'Isi alasannya.';
    }

    return length(text) > TEXT_LIMIT ? `Alasan paling banyak ${TEXT_LIMIT} karakter.` : null;
}

export function noteProblem(note: string): string | null {
    const text = note.trim();
    if (text === '') {
        return 'Isi catatan penanganan.';
    }

    return length(text) > TEXT_LIMIT ? `Catatan paling banyak ${TEXT_LIMIT} karakter.` : null;
}

export function yearsProblem(typed: string, limits: RetentionLimits): string | null {
    const text = typed.trim();
    if (!/^\d+$/.test(text)) {
        return 'Isi masa simpan dengan angka bulat.';
    }
    const years = Number(text);
    if (years < limits.min) {
        return `Masa simpan paling sedikit ${limits.min} tahun.`;
    }

    return years > limits.max ? `Masa simpan paling lama ${limits.max} tahun.` : null;
}

export function emptyHold(draft: Partial<HoldDraft> = {}): HoldDraft {
    return { scope: 'object', object: '', actor: '', from: '', until: '', reason: '', ...draft };
}

/** What a hold is sent as: only the fields of the scope it names. */
export function holdBody(draft: HoldDraft): Record<string, string | number> {
    const reason = draft.reason.trim();
    if (draft.scope === 'object') {
        const [kind = '', id = ''] = draft.object.trim().split(':');

        return { scope: 'object', object_kind: kind, object_id: Number(id), reason };
    }
    if (draft.scope === 'actor') {
        return { scope: 'actor', actor_sub: draft.actor.trim(), reason };
    }

    return { scope: 'period', from: draft.from, until: draft.until, reason };
}

/** What is missing from a hold, by field, before it is sent. The server judges again. */
export function holdProblem(draft: HoldDraft): Partial<Record<keyof HoldDraft, string>> {
    const problems: Partial<Record<keyof HoldDraft, string>> = {};
    if (draft.scope === 'object' && !/^[a-z_]+:[1-9]\d*$/.test(draft.object.trim())) {
        problems.object = 'Tulis objek sebagai jenis:nomor, misalnya employee:7.';
    }
    if (draft.scope === 'actor' && draft.actor.trim() === '') {
        problems.actor = 'Isi id akun pelaku.';
    }
    if (draft.scope === 'period') {
        if (draft.from === '') {
            problems.from = 'Pilih tanggal awal.';
        }
        if (draft.until === '') {
            problems.until = 'Pilih tanggal akhir.';
        } else if (draft.from !== '' && draft.until < draft.from) {
            problems.until = 'Tanggal akhir tidak boleh sebelum tanggal awal.';
        }
    }
    const reason = reasonProblem(draft.reason);
    if (reason) {
        problems.reason = reason;
    }

    return problems;
}

export function holdScopeText(scope: HoldScope): string {
    if (scope.kind === 'object') {
        return `Objek ${scope.object}`;
    }
    if (scope.kind === 'actor') {
        return `Pelaku ${scope.actor}`;
    }

    return `Periode ${formatDayOf(scope.from)} sampai ${formatDayOf(scope.until)}`;
}

/** How a person holds a permission, in words. */
export function routeText(route: PrivilegeRoute): string {
    if (route.kind === 'direct') {
        return 'Hibah langsung';
    }
    if (route.kind === 'platform') {
        return 'Administrator platform';
    }
    const role = route.role ?? '';

    return `Lewat peran ${Object.hasOwn(roleLabels, role) ? roleLabels[role as keyof typeof roleLabels] : role}`;
}

/** The trail of the person a finding is about, narrowed to the days it was found in. */
export function findingTrail(finding: Pick<Finding, 'actor' | 'window_start' | 'window_end'>): string {
    const from = todayInZone(new Date(finding.window_start));
    const until = todayInZone(new Date(finding.window_end));
    const query = `actor=${encodeURIComponent(finding.actor.sub)}&from=${from}&until=${until}`;

    return `${analyticsRoutes.trail}?${query}`;
}
