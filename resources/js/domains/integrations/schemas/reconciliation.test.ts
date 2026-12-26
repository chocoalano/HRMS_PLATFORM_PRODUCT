/** What the form of a reconciliation checks before a file leaves the browser. */
import { describe, expect, it } from 'vite-plus/test';

import { activeChoices, groupsOf, reconciliationProblems } from './reconciliation';

const limits = { max_ids: 50000, max_bytes: 5 * 1024 * 1024, reported_rows: 100 };
const file = (size: number, name = 'daftar.csv') => ({ name, size }) as File;

describe('the form of a reconciliation', () => {
    const valid = { kind: 'list', subscription: '4', from: '2026-12-01', to: '2026-12-14', file: file(1000) };

    it('is taken as it is', () => {
        expect(reconciliationProblems(valid, limits)).toEqual({});
        expect(reconciliationProblems({ ...valid, kind: 'internal', subscription: '', file: null }, limits)).toEqual(
            {},
        );
    });

    it('needs both days, and the end not before the start', () => {
        expect(reconciliationProblems({ ...valid, from: '' }, limits).from).toBe('Pilih tanggal awal.');
        expect(reconciliationProblems({ ...valid, to: '' }, limits).to).toBe('Pilih tanggal akhir.');
        expect(reconciliationProblems({ ...valid, from: '2026-12-15' }, limits).to).toBe(
            'Tanggal akhir tidak boleh sebelum tanggal awal.',
        );
    });

    it('needs a subscription and a list when it is against the receiver’s list', () => {
        expect(reconciliationProblems({ ...valid, subscription: '' }, limits).subscription).toBe(
            'Pilih langganan penerima.',
        );
        expect(reconciliationProblems({ ...valid, file: null }, limits).file).toBe('Pilih berkas daftar ID.');
    });

    it('refuses a list that is too big before sending it, and one that is not a table', () => {
        expect(reconciliationProblems({ ...valid, file: file(limits.max_bytes + 1) }, limits).file).toBe(
            'Berkas paling besar 5 MB.',
        );
        expect(reconciliationProblems({ ...valid, file: file(10, 'daftar.pdf') }, limits).file).toBe(
            'Berkas harus .csv, .xlsx, atau .xls.',
        );
    });
});

describe('the subscriptions a list can be checked against', () => {
    it('are the ones that are switched on', () => {
        expect(
            activeChoices([
                { id: 1, name: 'Satu', active: true },
                { id: 2, name: 'Dua', active: false },
            ]),
        ).toEqual([{ value: '1', label: 'Satu' }]);
    });
});

describe('the three groups a list falls into', () => {
    it('are what the receiver lacks, what HRMS does not know, and what both have', () => {
        const groups = groupsOf({ matched: 8, missing: 2, unknown: 1, duplicates: 3 });

        expect(groups.map((group) => group.key)).toEqual(['missing', 'unknown', 'matched']);
        expect(groups.map((group) => group.count)).toEqual([2, 1, 8]);
        expect(groups[2]?.note).toBe('3 ID tercatat lebih dari sekali di daftar.');
    });

    it('say nothing of duplicates when there are none', () => {
        expect(groupsOf({ matched: 8, missing: 0, unknown: 0, duplicates: 0 })[2]?.note).toBeNull();
    });
});
