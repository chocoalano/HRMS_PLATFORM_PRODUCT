/** What the form of watching access asks before it is sent, and how it is written back. */
import { describe, expect, it } from 'vite-plus/test';

import type { WatchSettings } from '../types';
import { draftOf, LIMITS, watchProblems, watchSentence } from './settings';

const defaults: WatchSettings = {
    burst_accesses: 30,
    burst_minutes: 10,
    distinct_employees: 50,
    refusals: 3,
    hours_from: 7,
    hours_until: 19,
    weekend_rest: true,
};

describe('the limits of watching access', () => {
    it('are the ones the server holds, which are written once', () => {
        expect(LIMITS).toEqual({
            burst_accesses: [10, 200],
            burst_minutes: [1, 60],
            distinct_employees: [10, 500],
            refusals: [2, 20],
            hours_from: [0, 23],
            hours_until: [1, 24],
        });
    });
});

describe('what is asked of the form', () => {
    it('nothing, when it is what the code has', () => {
        expect(watchProblems(draftOf(defaults))).toEqual({});
    });

    it('whole numbers within the limits, each said beside its field', () => {
        const problems = watchProblems({
            ...draftOf(defaults),
            burst_accesses: '9',
            burst_minutes: '0',
            distinct_employees: '501',
            refusals: '1',
        });

        expect(problems.burst_accesses).toBe('Isi angka bulat antara 10 dan 200.');
        expect(problems.burst_minutes).toBe('Isi angka bulat antara 1 dan 60.');
        expect(problems.distinct_employees).toBe('Isi angka bulat antara 10 dan 500.');
        expect(problems.refusals).toBe('Isi angka bulat antara 2 dan 20.');
    });

    it('not a blank, not a fraction, not a word', () => {
        for (const bad of ['', ' ', '12.5', 'dua belas', '-3', '0']) {
            expect(watchProblems({ ...draftOf(defaults), burst_accesses: bad }).burst_accesses, bad).toBeTruthy();
        }
        expect(watchProblems({ ...draftOf(defaults), burst_accesses: ' 12 ' })).toEqual({});
    });

    it('hours that start before they end, within the day', () => {
        expect(watchProblems({ ...draftOf(defaults), hours_from: '19', hours_until: '7' }).hours_until).toBe(
            'Jam selesai harus lebih akhir dari jam mulai.',
        );
        expect(watchProblems({ ...draftOf(defaults), hours_from: '8', hours_until: '8' }).hours_until).toBe(
            'Jam selesai harus lebih akhir dari jam mulai.',
        );
        expect(watchProblems({ ...draftOf(defaults), hours_from: '24' }).hours_from).toBe(
            'Isi angka bulat antara 0 dan 23.',
        );
        expect(watchProblems({ ...draftOf(defaults), hours_until: '25' }).hours_until).toBe(
            'Isi angka bulat antara 1 dan 24.',
        );
        expect(watchProblems({ ...draftOf(defaults), hours_from: '0', hours_until: '24' })).toEqual({});
    });
});

describe('what is sent', () => {
    it('is numbers, whatever was typed', () => {
        const sent = draftOf({ ...defaults, burst_accesses: 12 });

        expect(sent.burst_accesses).toBe('12');
        expect(watchSentence(defaults)).toBe(
            'Lonjakan: 30 baris dalam 10 menit. Cakupan: 50 karyawan berbeda sehari. Penolakan: 3 dalam satu jam. Jam kerja ekspor 07:00 sampai 19:00; Sabtu dan Minggu di luar jam kerja.',
        );
        expect(watchSentence({ ...defaults, hours_from: 9, hours_until: 24, weekend_rest: false })).toContain(
            'Jam kerja ekspor 09:00 sampai 24:00; Sabtu dan Minggu dihitung seperti hari lain.',
        );
    });
});
