/** How a figure is written, and where a trend and its bars are drawn. */
import { describe, expect, it } from 'vite-plus/test';

import type { CardBar, Group, Measure } from '../types';
import {
    barShares,
    barsOf,
    basisText,
    changeText,
    describeTrend,
    formatAmount,
    groupBars,
    headline,
    measureText,
    needsNote,
    noteProblem,
    shortDate,
    shortMonth,
    spanText,
    standingText,
    trendRows,
    trendShape,
    unitOf,
} from './dashboard';

const plain = (text: string) => text.replace(/ /g, ' ');
const frame = { width: 100, height: 50, left: 10, right: 10, top: 5, bottom: 5 };

describe('amounts', () => {
    it('are written with the unit they are of', () => {
        expect(formatAmount(5, 'people')).toBe('5 orang');
        expect(formatAmount(36.4, 'percent')).toBe('36,4%');
        expect(formatAmount(12.5, 'hours')).toBe('12,5 jam');
        expect(formatAmount(7.5, 'days')).toBe('7,5 hari');
        expect(plain(formatAmount(1250000, 'rupiah'))).toBe('Rp 1.250.000');
    });

    it('say what a figure is when it is not a number', () => {
        expect(measureText({ kind: 'empty' })).toBe('Belum ada data');
        expect(measureText({ kind: 'hidden', below: 5 })).toBe('Kurang dari 5 orang');
        expect(measureText({ kind: 'number', value: 3, unit: 'people' })).toBe('3 orang');
        expect(measureText({ kind: 'bars', bars: [] })).toBe('0 kelompok');
        const variance: Measure = {
            kind: 'variance',
            period: '2026-12',
            previous_period: '2026-11',
            gross: 1100,
            previous_gross: 1000,
            change: -100,
            percent: -10,
        };
        expect(plain(measureText(variance))).toBe('−Rp 100');
        expect(measureText({ ...variance, change: null, previous_gross: null })).toBe('Belum ada pembanding');
    });

    it('give a trend its one number and its unit', () => {
        expect(headline({ kind: 'number', value: 4, unit: 'hours' })).toBe(4);
        expect(headline({ kind: 'empty' })).toBeNull();
        expect(headline({ kind: 'hidden', below: 3 })).toBeNull();
        expect(unitOf({ kind: 'number', value: 4, unit: 'hours' })).toBe('hours');
        expect(unitOf({ kind: 'empty' })).toBeNull();
    });
});

describe('a change', () => {
    const earlier = { period: { from: '2026-11-01', to: '2026-11-14' }, basis: 'same_days' } as const;
    const wholeMonth = { period: { from: '2026-11-01', to: '2026-11-30' }, basis: 'last_full_month' } as const;

    it('is said in words, so that it is not told by color alone', () => {
        expect(changeText({ amount: 1, percent: 25 }, 'people', earlier)).toBe(
            'Naik 1 orang (25%) dibanding hari yang sama bulan lalu (1 Nov 2026 sampai 14 Nov 2026)',
        );
        expect(changeText({ amount: -2.5, percent: -10 }, 'hours', earlier)).toContain('Turun 2,5 jam (10%)');
        expect(changeText({ amount: 0, percent: 0 }, 'people', earlier)).toMatch(/^Tidak berubah dibanding/);
    });

    it('is in points, not in a percent of a percent, for a rate', () => {
        const text = changeText({ amount: 3.1, percent: 10 }, 'percent', earlier);

        expect(text).toContain('Naik 3,1 poin persentase');
        expect(text).not.toContain('(10%)');
    });

    it('has no share of what was nothing', () => {
        expect(changeText({ amount: 4, percent: null }, 'people', earlier)).toContain('Naik 4 orang dibanding');
    });

    it('says plainly when it is set against the whole of last month, and not the same days', () => {
        const text = changeText({ amount: -1.2, percent: -8 }, 'percent', wholeMonth);

        expect(text).toBe('Turun 1,2 poin persentase dibanding bulan lalu (penuh) (1 Nov 2026 sampai 30 Nov 2026)');
        expect(text).not.toContain('hari yang sama');
    });
});

describe('what a comparison is set against', () => {
    it('is named in a short phrase for each basis, which the card and the detail page share', () => {
        expect(basisText('same_days')).toBe('hari yang sama bulan lalu');
        expect(basisText('last_full_month')).toBe('bulan lalu (penuh)');
    });
});

describe('months and days', () => {
    it('are written short, in Indonesian', () => {
        expect(shortMonth('2026-12')).toBe('Des 2026');
        expect(shortMonth('2026-05')).toBe('Mei 2026');
        expect(shortMonth('nonsense')).toBe('nonsense');
        expect(shortDate('2026-11-14')).toBe('14 Nov 2026');
        expect(shortDate('2026-01-02')).toBe('2 Jan 2026');
        expect(spanText({ from: '2026-12-01', to: '2026-12-14' })).toBe('1 Des 2026 sampai 14 Des 2026');
    });
});

describe('a trend', () => {
    const point = (month: string, value: number | null) => ({ month, value });

    it('is drawn from the lowest to the highest of what it has, one dot for each month', () => {
        const shape = trendShape([point('2026-10', 2), point('2026-11', 4), point('2026-12', 6)], frame);

        expect(shape.low).toBe(2);
        expect(shape.high).toBe(6);
        expect(shape.dots.map((dot) => dot.x)).toEqual([10, 50, 90]);
        expect(shape.dots[0]!.y).toBe(45);
        expect(shape.dots[2]!.y).toBe(5);
        expect(shape.lines).toEqual(['10,45 50,25 90,5']);
    });

    it('puts a month without a number on the floor and breaks the line there', () => {
        const shape = trendShape(
            [point('2026-09', 1), point('2026-10', 2), point('2026-11', null), point('2026-12', 3)],
            frame,
        );

        expect(shape.dots[2]!.y).toBe(45);
        expect(shape.lines).toHaveLength(1);
        expect(shape.lines[0]!.split(' ')).toHaveLength(2);
    });

    it('is not divided by nothing when every month is the same', () => {
        const shape = trendShape([point('2026-11', 3), point('2026-12', 3)], frame);

        expect([shape.low, shape.high]).toEqual([2, 4]);
        expect(shape.dots.every((dot) => Number.isFinite(dot.y))).toBe(true);
    });

    it('is a table for those who do not see the picture, and a sentence for those who read it', () => {
        const points = [point('2026-11', 4), point('2026-12', null)];

        expect(trendRows(points, 'people')).toEqual([
            ['November 2026', '4 orang'],
            ['Desember 2026', 'Tidak tersedia'],
        ]);
        expect(describeTrend([point('2026-11', 4), point('2026-12', 6)], 'people')).toBe(
            'Tren 2 bulan, dari 4 orang pada Nov 2026 ke 6 orang pada Des 2026; terendah 4 orang, tertinggi 6 orang.',
        );
        expect(describeTrend([point('2026-12', null)], 'people')).toBe(
            'Tidak ada angka dalam dua belas bulan terakhir.',
        );
    });
});

describe('bars', () => {
    it('are as long as their share of the longest, and never quite nothing', () => {
        const bars = [
            { label: 'a', value: 10, text: '10', hidden: false },
            { label: 'b', value: 5, text: '5', hidden: false },
            { label: 'c', value: 0.1, text: '0', hidden: false },
            { label: 'd', value: null, text: 'x', hidden: true },
        ];

        expect(barShares(bars)).toEqual([1, 0.5, 0.02, 0]);
        expect(barShares([{ label: 'a', value: 0, text: '0', hidden: false }])).toEqual([0]);
    });

    it('are drawn once for each dimension, named in words, with the small groups hidden', () => {
        const bars: CardBar[] = [
            { group: 'gender', key: 'female', value: 6, below: null, rate: null },
            { group: 'gender', key: 'male', value: null, below: 5, rate: null },
            { group: 'funnel', key: 'Wawancara', value: 4, below: null, rate: 40 },
        ];
        const drawn = barsOf(bars);

        expect(drawn.map((chart) => chart.title)).toEqual(['Jenis kelamin', 'Tahap rekrutmen']);
        expect(drawn[0]!.bars.map((bar) => [bar.label, bar.text, bar.hidden])).toEqual([
            ['Perempuan', '6', false],
            ['Laki-laki', '<5 orang', true],
        ]);
        expect(drawn[1]!.bars[0]!.text).toBe('4 (40%)');
    });

    it('are the groups of a branch or a department, with how many people each has', () => {
        const groups: Group[] = [
            { label: 'Jakarta', people: 9, value: { kind: 'number', value: 3.5, unit: 'percent' } },
            { label: 'Medan', people: '<5', value: null },
        ];
        const bars = groupBars(groups);

        expect(bars.map((bar) => [bar.label, bar.people, bar.hidden, bar.value])).toEqual([
            ['Jakarta', '9', false, 3.5],
            ['Medan', '<5', true, null],
        ]);
        expect(bars.map((bar) => bar.text)).toEqual(['3,5%', 'Disembunyikan']);
    });
});

describe('where a metric stands', () => {
    const row = { state: 'draft', certified_version: null, class: 'operational' };

    it('is said in words', () => {
        expect(standingText({ ...row, standing: 'official', state: 'certified', certified_version: 2 })).toBe(
            'Tersertifikasi (v2)',
        );
        expect(standingText({ ...row, standing: 'official', state: 'certified' })).toBe('Tersertifikasi');
        expect(standingText({ ...row, standing: 'unofficial' })).toBe('Belum tersertifikasi: tampil dengan label');
        // The formula changed after it was certified: the old certification counts for nothing, and says so.
        expect(standingText({ ...row, standing: 'unofficial', certified_version: 1, version: 2 })).toBe(
            'Belum tersertifikasi pada versi 2 (v1 sudah disertifikasi): tampil dengan label, perlu disahkan ulang',
        );
        expect(standingText({ ...row, standing: 'hidden', class: 'payroll', certified_version: 1, version: 2 })).toBe(
            'Belum tersertifikasi pada versi 2 (v1 sudah disertifikasi): tidak tampil sebagai angka, perlu disahkan ulang',
        );
        expect(standingText({ ...row, standing: 'hidden', class: 'payroll' })).toBe(
            'Belum tersertifikasi: tidak tampil sebagai angka',
        );
        expect(standingText({ ...row, standing: 'hidden', state: 'retired' })).toBe('Dipensiunkan: tidak tampil');
    });

    it('asks what a figure was checked against for money and the law, and for nothing else', () => {
        expect(needsNote('payroll')).toBe(true);
        expect(needsNote('legal')).toBe(true);
        expect(needsNote('operational')).toBe(false);
        expect(noteProblem('', 'payroll')).toBe('Isi catatan validasi: angka ini dicocokkan dengan apa.');
        expect(noteProblem('  ', 'operational')).toBeNull();
        expect(noteProblem('Cocok dengan laporan Finance', 'payroll')).toBeNull();
        expect(noteProblem('x'.repeat(501), 'operational')).toBe('Catatan validasi paling banyak 500 karakter.');
    });
});
