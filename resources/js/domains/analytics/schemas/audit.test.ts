/** What the pages of the trail work out for themselves: the address of a filter, what a note needs, and how a hold is read. */
import { describe, expect, it } from 'vite-plus/test';

import type { Finding, LegalHold, TrailEntry, TrailFilters } from '../types';
import {
    emptyFilters,
    filterAddress,
    findingTrail,
    holdBody,
    holdProblem,
    holdScopeText,
    noteProblem,
    reasonProblem,
    routeText,
    rowActions,
    yearsProblem,
} from './audit';

const filters = (parts: Partial<TrailFilters> = {}): TrailFilters => ({ ...emptyFilters(), ...parts });

const entry = (parts: Partial<TrailEntry> = {}): TrailEntry => ({
    id: 7,
    at: '2026-12-14T05:00:00Z',
    actor: { sub: 'sub-1', name: 'Auditor Intan' },
    action: 'employee.updated',
    label: 'Data karyawan diubah',
    category: 'change',
    sensitive: false,
    subject: { text: 'E-1', kind: 'employee', id: 1, name: 'Dewi Lestari' },
    correlation_id: 'c-1',
    purpose: null,
    meta: { changed: ['phone'] },
    before: null,
    after: null,
    corrections: [],
    ...parts,
});

describe('the address of a filter', () => {
    it('keeps what was asked and drops what was left empty', () => {
        expect(filterAddress(filters({ category: 'export', actor: '  ' }))).toEqual({ category: 'export' });
        expect(filterAddress(filters())).toEqual({});
    });

    it('says the day as it is typed, and carries the cursor when there is one', () => {
        expect(filterAddress(filters({ from: '2026-12-01', until: '2026-12-14' }), 42)).toEqual({
            from: '2026-12-01',
            until: '2026-12-14',
            before: 42,
        });
    });

    it('trims what was typed', () => {
        expect(filterAddress(filters({ object: ' employee:7 ', correlation_id: ' c-1 ' }))).toEqual({
            object: 'employee:7',
            correlation_id: 'c-1',
        });
    });
});

describe('what a row offers', () => {
    it('offers nothing that changes or removes the row, to anyone', () => {
        for (const manage of [true, false]) {
            const actions = rowActions(entry(), { manage });

            expect(actions).not.toContain('edit');
            expect(actions).not.toContain('delete');
            expect(actions).not.toContain('update');
        }
    });

    it('offers a note and a hold only to whoever keeps the trail', () => {
        expect(rowActions(entry(), { manage: true })).toEqual(['correct', 'hold_object', 'hold_actor']);
        expect(rowActions(entry(), { manage: false })).toEqual([]);
    });

    it('offers a hold on what the row has, and no more', () => {
        expect(rowActions(entry({ subject: null }), { manage: true })).toEqual(['correct', 'hold_actor']);
        expect(rowActions(entry({ actor: null }), { manage: true })).toEqual(['correct', 'hold_object']);
        expect(
            rowActions(entry({ subject: { text: 'x', kind: null, id: null, name: null } }), { manage: true }),
        ).toEqual(['correct', 'hold_actor']);
    });
});

describe('what a note, a decision and a hold must say', () => {
    it('wants a reason, and not a blank one', () => {
        expect(reasonProblem('')).toBe('Isi alasannya.');
        expect(reasonProblem('   ')).toBe('Isi alasannya.');
        expect(reasonProblem('Salah ketik')).toBeNull();
    });

    it('wants it short enough for the trail to keep', () => {
        expect(reasonProblem('x'.repeat(500))).toBeNull();
        expect(reasonProblem('x'.repeat(501))).toBe('Alasan paling banyak 500 karakter.');
    });

    it('wants a note on a finding, in the same measure', () => {
        expect(noteProblem('')).toBe('Isi catatan penanganan.');
        expect(noteProblem('Sudah dicek dengan atasan')).toBeNull();
        expect(noteProblem('x'.repeat(501))).toBe('Catatan paling banyak 500 karakter.');
    });

    it('keeps the years within what the trail allows', () => {
        const limits = { min: 5, max: 50 };

        expect(yearsProblem('4', limits)).toBe('Masa simpan paling sedikit 5 tahun.');
        expect(yearsProblem('51', limits)).toBe('Masa simpan paling lama 50 tahun.');
        expect(yearsProblem('lima', limits)).toBe('Isi masa simpan dengan angka bulat.');
        expect(yearsProblem('5.5', limits)).toBe('Isi masa simpan dengan angka bulat.');
        expect(yearsProblem('', limits)).toBe('Isi masa simpan dengan angka bulat.');
        expect(yearsProblem('7', limits)).toBeNull();
    });
});

describe('a hold', () => {
    it('says what it keeps by the scope the person chose', () => {
        expect(
            holdBody({ scope: 'object', object: 'employee:7', actor: '', from: '', until: '', reason: ' Sengketa ' }),
        ).toEqual({
            scope: 'object',
            object_kind: 'employee',
            object_id: 7,
            reason: 'Sengketa',
        });
        expect(
            holdBody({ scope: 'actor', object: '', actor: 'sub-9', from: '', until: '', reason: 'Selidik' }),
        ).toEqual({
            scope: 'actor',
            actor_sub: 'sub-9',
            reason: 'Selidik',
        });
        expect(
            holdBody({
                scope: 'period',
                object: '',
                actor: '',
                from: '2026-12-01',
                until: '2026-12-31',
                reason: 'Audit',
            }),
        ).toEqual({ scope: 'period', from: '2026-12-01', until: '2026-12-31', reason: 'Audit' });
    });

    it('names what is missing before it is sent', () => {
        const base = { scope: 'object' as const, object: '', actor: '', from: '', until: '', reason: 'Sengketa' };

        expect(holdProblem(base)).toEqual({ object: 'Tulis objek sebagai jenis:nomor, misalnya employee:7.' });
        expect(holdProblem({ ...base, object: 'employee:7' })).toEqual({});
        expect(holdProblem({ ...base, scope: 'actor' })).toEqual({ actor: 'Isi id akun pelaku.' });
        expect(holdProblem({ ...base, scope: 'period', from: '2026-12-31', until: '2026-12-01' })).toEqual({
            until: 'Tanggal akhir tidak boleh sebelum tanggal awal.',
        });
        expect(holdProblem({ ...base, scope: 'period' })).toEqual({
            from: 'Pilih tanggal awal.',
            until: 'Pilih tanggal akhir.',
        });
        expect(holdProblem({ ...base, object: 'employee:7', reason: '' })).toEqual({ reason: 'Isi alasannya.' });
    });

    it('reads a scope as words', () => {
        const hold = (scope: LegalHold['scope']) => holdScopeText(scope);

        expect(hold({ kind: 'object', object: 'employee:7' })).toBe('Objek employee:7');
        expect(hold({ kind: 'actor', actor: 'Sari Wijaya' })).toBe('Pelaku Sari Wijaya');
        expect(hold({ kind: 'period', from: '2026-12-01T00:00:00Z', until: '2026-12-31T16:59:59Z' })).toMatch(
            /^Periode .+ sampai .+$/,
        );
    });
});

describe('who holds a permission', () => {
    it('marks what was given to the person by name', () => {
        expect(routeText({ kind: 'direct', role: null, since: null })).toBe('Hibah langsung');
        expect(routeText({ kind: 'role', role: 'hr_manager', since: null })).toBe('Lewat peran Manajer HR');
        expect(routeText({ kind: 'platform', role: null, since: null })).toBe('Administrator platform');
    });
});

describe('from a finding to the trail', () => {
    it('opens the trail on the person and the window it was found in', () => {
        const finding = {
            actor: { sub: 'sub-1', name: 'Eko' },
            window_start: '2026-12-14T03:00:00Z',
            window_end: '2026-12-14T03:10:00Z',
        } as Finding;

        expect(findingTrail(finding)).toMatch(/^\/audit\/trail\?actor=sub-1&from=2026-12-14&until=2026-12-14$/);
    });
});
