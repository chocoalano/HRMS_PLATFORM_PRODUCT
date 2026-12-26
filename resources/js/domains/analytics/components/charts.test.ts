/** The cards and the charts of the dashboard: what they draw, and the table that stands for each chart. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { Card, CardBar, TrendPoint } from '../types';
import BarChart from './BarChart.vue';
import CertificationBadge from './CertificationBadge.vue';
import DataTableFallback from './DataTableFallback.vue';
import FreshnessStamp from './FreshnessStamp.vue';
import MetricCard from './MetricCard.vue';
import TrendChart from './TrendChart.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h } = await import('vue');

    return {
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    h('a', { href: props.href }, slots.default?.()),
        }),
    };
});

async function render(component: Component, props: Record<string, unknown>) {
    const html = (await renderToString(createSSRApp({ render: () => h(component, props) }))).replace(/<!--.*?-->/g, '');

    return {
        html,
        text: html
            .replace(/<[^>]+>/g, ' ')
            .replace(/&lt;/g, '<')
            .replace(/&gt;/g, '>')
            .replace(/\u00a0/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

const months = ['01', '02', '03', '04', '05', '06', '07', '08', '09', '10', '11', '12'];
const trend = (values: (number | null)[]): TrendPoint[] =>
    values.map((value, at) => ({ month: `2026-${months[at]}`, value }));

const card = (parts: Partial<Card> = {}): Card => ({
    metric: 'headcount',
    name: 'Jumlah karyawan',
    version: 1,
    class: 'operational',
    certified: true,
    state: 'ready',
    figure: {
        period: { from: '2026-12-01', to: '2026-12-14' },
        value: { kind: 'number', value: 5, unit: 'people' },
        earlier: {
            period: { from: '2026-11-01', to: '2026-11-14' },
            value: { kind: 'number', value: 4, unit: 'people' },
            basis: 'same_days',
        },
        change: { amount: 1, percent: 25 },
        trend: trend([3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5]),
        as_of: '2026-12-14T03:00:00Z',
        source: { dataset: 'employees.roster', rows: 8, snapshot: null },
    },
    ...parts,
});

describe('the badge of certification', () => {
    it('says the version in words and an icon, certified or not', async () => {
        const yes = await render(CertificationBadge, { certified: true, version: 2 });
        const no = await render(CertificationBadge, { certified: false, version: 1 });

        expect(yes.text).toContain('Tersertifikasi · v2');
        expect(yes.html).toContain('data-certified="true"');
        expect(no.text).toContain('Belum tersertifikasi · v1');
        expect(no.html).toContain('data-certified="false"');
        expect(yes.html).toContain('aria-hidden="true"');
    });
});

describe('the stamp of freshness', () => {
    it('says when it was read, over which days, and where from', async () => {
        const stamp = await render(FreshnessStamp, {
            asOf: '2026-12-14T03:00:00Z',
            period: { from: '2026-12-01', to: '2026-12-14' },
            source: { dataset: 'payroll.period_figures', rows: 2, snapshot: '2026-11 v2 #7' },
        });

        expect(stamp.text).toContain('Periode 1 Des 2026 sampai 14 Des 2026');
        expect(stamp.text).toMatch(/Dibaca 14 Des 2026/);
        expect(stamp.text).toContain('Sumber: Angka payroll per periode (2 baris)');
        expect(stamp.text).toContain('Snapshot payroll: 2026-11 v2 #7');
    });
});

describe('the table that stands for a chart', () => {
    it('is hidden for the eye and there for a screen reader, and seen when asked for', async () => {
        const props = { id: 't-1', caption: 'Angka', columns: ['Bulan', 'Angka'], rows: [['Jan', '3']] };
        const hidden = await render(DataTableFallback, props);
        const seen = await render(DataTableFallback, { ...props, visible: true });

        expect(hidden.html).toContain('id="t-1"');
        expect(hidden.html).toContain('sr-only');
        expect(hidden.text).toContain('Bulan Angka Jan 3');
        expect(hidden.html).toContain('scope="col"');
        expect(seen.html).not.toContain('sr-only');
    });
});

describe('the trend', () => {
    it('is a picture with a name, a description, and a table of the same numbers behind it', async () => {
        const chart = await render(TrendChart, {
            points: trend([3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5]),
            unit: 'people',
            title: 'Tren Jumlah karyawan',
        });
        const described = /aria-describedby="([^"]+)"/.exec(chart.html)?.[1];

        expect(chart.html).toContain('role="img"');
        expect(chart.html).toMatch(
            /aria-label="Tren Jumlah karyawan\. Tren 12 bulan, dari 3 orang pada Jan 2026 ke 5 orang pada Des 2026/,
        );
        expect(described).toBeTruthy();
        expect(chart.html).toContain(`id="${described}"`);
        // Twelve rows of the same numbers, one a month.
        expect((chart.html.match(/<tr/g) ?? []).length).toBe(13);
        expect(chart.text).toContain('Januari 2026 3 orang');
        expect(chart.text).toContain('Desember 2026 5 orang');
        expect(chart.text).toContain('Tampilkan sebagai tabel');
        expect(chart.html).toContain('<polyline');
    });

    it('shows a month that could not be said as an open dot and a row that says so', async () => {
        const chart = await render(TrendChart, {
            points: trend([3, null, 4]),
            unit: 'people',
            title: 'Tren',
        });

        expect(chart.html).toContain('data-missing="true"');
        expect(chart.text).toContain('Februari 2026 Tidak tersedia');
    });

    it('has a toggle in its small form too, so that every chart can be read as a table', async () => {
        const small = await render(TrendChart, { points: trend([3, 4]), unit: 'people', title: 'Tren', compact: true });

        expect(small.text).toContain('Tampilkan sebagai tabel');
        expect(small.html).toContain('role="img"');
    });
});

describe('the bars', () => {
    const bars = [
        { label: 'Perempuan', value: 3, text: '3', hidden: false },
        { label: 'Laki-laki', value: null, text: '<5 orang', hidden: true },
    ];

    it('tell a hidden group by its dashed outline and by its words, not by color', async () => {
        const chart = await render(BarChart, { bars, title: 'Jenis kelamin', column: 'Orang' });

        expect(chart.html).toContain('role="img"');
        expect(chart.html).toContain('data-hidden="true"');
        expect(chart.html).toContain('stroke-dasharray');
        expect(chart.text).toContain('<5 orang');
        expect(chart.html).toMatch(/aria-describedby="batang-[^"]+"/);
        expect(chart.text).toContain('Kelompok Orang');
        expect(chart.text).toContain('Laki-laki <5 orang');
        expect(chart.text).toContain('Tampilkan sebagai tabel');
    });

    it('add a column of people when the groups are branches or departments', async () => {
        const chart = await render(BarChart, {
            bars: [{ label: 'Cabang 1', value: null, text: 'Disembunyikan', hidden: true, people: '<5' }],
            title: 'Per cabang',
            column: 'Angka',
        });

        expect(chart.text).toContain('Kelompok Orang Angka');
        expect(chart.text).toContain('Cabang 1 <5 Disembunyikan');
    });
});

describe('a metric card', () => {
    it('has the number, the change in words, the trend, the version, when it was read and where from', async () => {
        const drawn = await render(MetricCard, { card: card() });

        expect(drawn.text).toContain('Jumlah karyawan');
        expect(drawn.html).toMatch(/data-slot="metric-value"[^>]*>\s*5 orang/);
        expect(drawn.text).toContain('Naik 1 orang (25%) dibanding hari yang sama bulan lalu');
        expect(drawn.text).toContain('Tersertifikasi · v1');
        expect(drawn.html).toContain('role="img"');
        expect(drawn.text).toContain('Dibaca 14 Des 2026');
        expect(drawn.text).toContain('Sumber: Daftar karyawan (8 baris)');
        expect(drawn.html).toContain('href="/analytics/metrics/headcount"');
        expect(drawn.html).toContain('data-metric="headcount"');
    });

    it('says it is set against the whole of last month when that is what it is set against', async () => {
        const base = card();
        const whole = card({
            metric: 'absence_rate',
            name: 'Tingkat mangkir',
            figure: {
                ...base.figure!,
                value: { kind: 'number', value: 6.3, unit: 'percent' },
                earlier: {
                    period: { from: '2026-11-01', to: '2026-11-30' },
                    value: { kind: 'number', value: 25, unit: 'percent' },
                    basis: 'last_full_month',
                },
                change: { amount: -18.7, percent: -74.8 },
            },
        });
        const drawn = await render(MetricCard, { card: whole });

        expect(drawn.text).toContain('Turun 18,7 poin persentase dibanding bulan lalu (penuh)');
        expect(drawn.text).not.toContain('hari yang sama');
    });

    it('is labelled when it is not certified', async () => {
        const drawn = await render(MetricCard, { card: card({ certified: false }) });

        expect(drawn.text).toContain('Belum tersertifikasi · v1');
        expect(drawn.text).not.toContain('Tersertifikasi · v1');
    });

    it('says a figure is hidden for too few people, without a number', async () => {
        const hidden = card({
            figure: {
                ...card().figure!,
                value: { kind: 'hidden', below: 5 },
                change: null,
                trend: trend([null, null]),
            },
        });
        const drawn = await render(MetricCard, { card: hidden });

        expect(drawn.text).toContain('Kurang dari 5 orang');
        expect(drawn.text).toContain('melindungi privasi');
        expect(drawn.html).not.toContain('role="img"');
    });

    it('draws the groups of a breakdown as bars with their table', async () => {
        const bars: CardBar[] = [{ group: 'gender', key: 'female', value: 3, below: null, rate: null }];
        const drawn = await render(MetricCard, {
            card: card({ figure: { ...card().figure!, value: { kind: 'bars', bars }, change: null } }),
        });

        expect(drawn.text).toContain('1 kelompok');
        expect(drawn.html).toContain('data-chart="bars"');
        expect(drawn.text).toContain('Perempuan 3');
    });

    it('is a card that says so when its metric broke, and offers the detail all the same', async () => {
        const drawn = await render(MetricCard, { card: card({ state: 'failed', figure: null }) });

        expect(drawn.text).toContain('Angka ini gagal dimuat');
        expect(drawn.text).toContain('Metrik lain tidak terpengaruh');
        expect(drawn.html).toContain('data-state="failed"');
        expect(drawn.html).not.toContain('role="img"');
    });
});
