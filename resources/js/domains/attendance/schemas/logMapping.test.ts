import { describe, expect, it } from 'vite-plus/test';

import { emptyChoices, guessChoices, mappingFrom } from './logMapping';

const rows = [
    ['Nama', 'No. ID', 'Tanggal', 'Jam', 'Status'],
    ['Andi', '0012', '14/12/2026', '07.55', 'C/In'],
];

describe('laying out a machine log', () => {
    it('guesses the columns from their names', () => {
        expect(guessChoices(rows)).toMatchObject({ pin: '1', date: '2', clock: '3', status: '4' });
    });

    it('keeps a column by its name, and the words for arriving and leaving apart', () => {
        const mapping = mappingFrom({ ...guessChoices(rows), arriving: 'C/In, Masuk', leaving: 'C/Out' }, rows);

        expect(mapping).toEqual({
            header_row: true,
            pin: 'No. ID',
            time: { date: 'Tanggal', clock: 'Jam', order: 'dmy' },
            zone: null,
            status: { column: 'Status', in: ['C/In', 'Masuk'], out: ['C/Out'] },
            direction: 'column',
        });
    });

    it('keeps a column by its place when the file has no names or the name is shared', () => {
        const unnamed = { ...emptyChoices(), header_row: false, pin: '0', date: '1', auto: true };
        expect(mappingFrom(unnamed, rows)).toMatchObject({ pin: 0, status: null, direction: 'auto' });

        const shared = [['ID', 'ID', 'Waktu']];
        expect(mappingFrom({ ...emptyChoices(), pin: '1', date: '2' }, shared)).toMatchObject({
            pin: 1,
            time: { date: 'Waktu', clock: null },
        });
    });
});
