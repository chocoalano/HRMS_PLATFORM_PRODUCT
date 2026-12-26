/** The page of one metric and the catalog of metrics: their four states, and what each tells and offers. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { CatalogRow, Card, Detail, Group, MetricDefinition } from '../types';
import CatalogIndex from './catalog/Index.vue';
import MetricShow from './metrics/Show.vue';

const inertia = vi.hoisted(() => ({
    can: {} as Record<string, boolean>,
    errors: {} as Record<string, string>,
}));

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h, reactive } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    h('a', { href: props.href }, slots.default?.()),
        }),
        router: { get: vi.fn(), post: vi.fn() },
        usePage: () => ({
            props: { appName: 'HRMS', errors: inertia.errors, auth: { can: inertia.can } },
            flash: {},
        }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: {},
                processing: false,
                clearErrors: vi.fn(),
                transform: vi.fn(),
                reset: vi.fn(),
                post: vi.fn(),
                put: vi.fn(),
            }),
    };
});

async function render(page: Component, props: Record<string, unknown>) {
    const html = (await renderToString(createSSRApp({ render: () => h(page, { tenant: 't-1', ...props }) }))).replace(
        /<!--.*?-->/g,
        '',
    );

    return {
        html,
        text: html
            .replace(/<[^>]+>/g, ' ')
            .replace(/&lt;/g, '<')
            .replace(/&gt;/g, '>')
            .replace(/ /g, ' ')
            .replace(/\s+/g, ' '),
    };
}

beforeEach(() => {
    inertia.can = { 'analytics.view': true };
    inertia.errors = {};
});

const metric: MetricDefinition = {
    key: 'headcount',
    name: 'Jumlah karyawan',
    version: 1,
    formula: 'Karyawan yang sudah mulai bekerja dan belum berhenti pada hari terakhir periode.',
    dataset: 'employees.roster',
    aggregate: 'count',
    class: 'operational',
    sensitivity: 'internal',
    floor: 'team',
    owner_role: 'hr',
    freshness: 'live',
};

const trend = (values: (number | null)[]) =>
    values.map((value, at) => ({ month: `2026-${String(at + 1).padStart(2, '0')}`, value }));

const card = (parts: Partial<Card> = {}): Card => ({
    metric: 'headcount',
    name: 'Jumlah karyawan',
    version: 1,
    class: 'operational',
    certified: false,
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

const groups: Group[] = [
    { label: 'Cabang 1', people: '<5', value: null },
    { label: 'Cabang 2', people: 6, value: { kind: 'number', value: 3, unit: 'people' } },
];

const detail = (parts: Partial<Detail> = {}): Detail => ({
    card: card(),
    branches: groups,
    departments: [{ label: 'Operasional', people: '<5', value: null }],
    ...parts,
});

describe('the page of a metric', () => {
    it('is loading until the figures come, and still says what the metric is', async () => {
        const page = await render(MetricShow, { metric });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).toContain('Jumlah karyawan');
        expect(page.text).toContain(metric.formula);
        expect(page.text).not.toContain('Bulan berjalan');
    });

    it('shows the number, how it moved, its certification, when it was read and the twelve months', async () => {
        const page = await render(MetricShow, { metric, detail: detail() });

        expect(page.html).toMatch(/data-slot="metric-value"[^>]*>\s*5 orang/);
        expect(page.text).toContain('Naik 1 orang (25%)');
        expect(page.text).toContain('Belum tersertifikasi · v1');
        expect(page.text).toContain('Metrik ini belum tersertifikasi');
        expect(page.text).toContain('Dibaca 14 Des 2026');
        expect(page.text).toContain('Sumber: Daftar karyawan (8 baris)');
        expect(page.text).toContain('Tren dua belas bulan');
        expect(page.html).toContain('role="img"');
        expect(page.text).toContain('Tampilkan sebagai tabel');
        // A table of the same twelve months is on the page for a screen reader.
        expect(page.text).toContain('Januari 2026 3 orang');
    });

    it('hides a group of too few people and says how many stand behind the others, in a table as well', async () => {
        const page = await render(MetricShow, { metric, detail: detail() });

        expect(page.text).toContain('Per cabang');
        expect(page.text).toContain('Cabang 1 <5 Disembunyikan');
        expect(page.text).toContain('Cabang 2 6 3 orang');
        expect(page.text).toContain('Per departemen');
        expect(page.text).toContain('Operasional <5 Disembunyikan');
        expect(page.text).toContain('tidak diberi angka');
    });

    it('says a metric cannot be cut when its dataset has no branch or department', async () => {
        const page = await render(MetricShow, { metric, detail: detail({ branches: null, departments: null }) });

        expect(page.text).toContain('Metrik ini tidak bisa dipecah per cabang.');
        expect(page.text).toContain('Metrik ini tidak bisa dipecah per departemen.');
    });

    it('draws a breakdown such as the composition of the workforce chart by chart', async () => {
        const bars = [
            { group: 'gender', key: 'female', value: 3, below: null, rate: null },
            { group: 'gender', key: 'male', value: null, below: 5, rate: null },
        ];
        const page = await render(MetricShow, {
            metric,
            detail: detail({
                card: card({ figure: { ...card().figure!, value: { kind: 'bars', bars }, change: null } }),
            }),
        });

        expect(page.text).toContain('Jenis kelamin');
        expect(page.text).toContain('Perempuan 3');
        expect(page.text).toContain('Laki-laki <5 orang');
    });

    it('says there is nothing yet, rather than drawing a zero', async () => {
        const page = await render(MetricShow, {
            metric,
            detail: detail({
                card: card({
                    certified: true,
                    figure: { ...card().figure!, value: { kind: 'empty' }, change: null, trend: trend([null, null]) },
                }),
            }),
        });

        expect(page.text).toContain('Belum ada data');
        expect(page.text).toContain('Tersertifikasi · v1');
    });

    it('says the metric broke', async () => {
        const page = await render(MetricShow, {
            metric,
            detail: detail({ card: card({ state: 'failed', figure: null }) }),
        });

        expect(page.text).toContain('Angka ini gagal dimuat');
        expect(page.html).not.toContain('role="img"');
    });

    it('says the person may not look', async () => {
        inertia.can = {};
        const page = await render(MetricShow, { metric, detail: detail() });

        expect(page.text).toContain('Anda tidak punya izin melihat angka analitik');
        expect(page.text).not.toContain('Bulan berjalan');
    });

    it('guides the reader and has stops of its own to tour', async () => {
        const page = await render(MetricShow, { metric, detail: detail() });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        for (const target of ['angka', 'tren', 'cabang', 'rumus']) {
            expect(page.html, target).toContain(`data-tour="${target}"`);
        }
    });
});

const row = (parts: Partial<CatalogRow> = {}): CatalogRow => ({
    ...metric,
    state: 'draft',
    standing: 'unofficial',
    owner: null,
    certified_version: null,
    certified_by: null,
    certified_at: null,
    note: null,
    ...parts,
});

const rows: CatalogRow[] = [
    row(),
    row({
        key: 'payroll_variance',
        name: 'Selisih payroll antarperiode',
        class: 'payroll',
        dataset: 'payroll.period_figures',
        standing: 'hidden',
        owner_role: 'finance',
    }),
    row({
        key: 'joiners',
        name: 'Karyawan baru',
        state: 'certified',
        standing: 'official',
        owner: 'Sari Wijaya',
        certified_version: 1,
        certified_by: 'Manajer Analitik',
        certified_at: '2026-12-10T03:00:00Z',
        note: 'Cocok dengan daftar gaji',
    }),
];

const props = { can: { manage: false }, owners: [], metrics: rows };

/** The inside of each button on the page, from its attributes to the end of its label. */
const buttons = (html: string) =>
    html
        .split('<button')
        .slice(1)
        .map((chunk) => chunk.slice(0, chunk.indexOf('</button>')));
const isCertify = (button: string) => /Sertifikasi\s*$/.test(button);

describe('the catalog', () => {
    it('is loading until the list comes', async () => {
        const page = await render(CatalogIndex, { ...props, metrics: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).not.toContain('Selisih payroll antarperiode');
    });

    it('lists each metric with its version, class, status and owner, and links only what has a figure', async () => {
        const page = await render(CatalogIndex, props);

        expect(page.text).toContain('Jumlah karyawan');
        expect(page.text).toContain('Versi 1 · Daftar karyawan');
        expect(page.text).toContain('Belum tersertifikasi: tampil dengan label');
        expect(page.text).toContain('Belum tersertifikasi: tidak tampil sebagai angka');
        expect(page.text).toContain('Tersertifikasi (v1)');
        expect(page.text).toContain('Oleh Manajer Analitik');
        expect(page.text).toContain('Sari Wijaya');
        expect(page.text).toContain('Belum ada (HR)');
        expect(page.text).toContain('Belum ada (Keuangan)');
        expect(page.html).toContain('href="/analytics/metrics/headcount"');
        expect(page.html).not.toContain('href="/analytics/metrics/payroll_variance"');
    });

    it('offers no change to someone who only looks, and keeps the notes of validation from them', async () => {
        const page = await render(CatalogIndex, { ...props, metrics: rows.map((one) => ({ ...one, note: null })) });

        expect(buttons(page.html).filter(isCertify)).toHaveLength(0);
        expect(page.text).not.toContain('Aksi');
        expect(page.text).toContain('Halaman ini hanya dibaca');
        expect(page.text).not.toContain('Dicocokkan dengan');
    });

    it('offers the manager an owner and a certification, and not a second certification of what is certified', async () => {
        inertia.can = { 'analytics.view': true, 'analytics.manage': true };
        const page = await render(CatalogIndex, {
            ...props,
            can: { manage: true },
            owners: [{ value: 'sub-1', label: 'Sari Wijaya' }],
        });

        expect(page.text).toContain('Aksi');
        expect(page.text.match(/Pemilik/g)?.length).toBeGreaterThan(3);
        expect(page.text).toContain('Dicocokkan dengan: Cocok dengan daftar gaji');
        const certify = buttons(page.html).filter(isCertify);
        expect(certify).toHaveLength(3);
        expect(certify.filter((button) => /\sdisabled(?=[\s=>])/.test(button))).toHaveLength(1);
    });

    it('says what was refused', async () => {
        inertia.errors = { owner: 'Pemilik metrik tidak boleh mensertifikasi metriknya sendiri.' };
        const page = await render(CatalogIndex, props);

        expect(page.text).toContain('Pemilik metrik tidak boleh mensertifikasi metriknya sendiri.');
    });

    it('says the person may not look', async () => {
        inertia.can = {};
        const page = await render(CatalogIndex, props);

        expect(page.text).toContain('Anda tidak punya izin melihat katalog metrik');
        expect(page.text).not.toContain('Selisih payroll antarperiode');
    });

    it('guides the reader, with stops of its own', async () => {
        const page = await render(CatalogIndex, props);

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="daftar"');
        expect(page.html).toContain('data-tour="status"');
    });
});
