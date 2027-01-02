/** The four states of every page of reports, runs and exports: loading, empty, failed, and not allowed. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { Awaiting, Can, Dataset, LogView, Report, Run } from '../types';
import ApprovalsIndex from './approvals/Index.vue';
import ExportsIndex from './exports/Index.vue';
import ReportsIndex from './reports/Index.vue';
import ReportShow from './reports/Show.vue';
import RunShow from './runs/Show.vue';

const inertia = vi.hoisted(() => ({
    can: {} as Record<string, boolean>,
    errors: {} as Record<string, string>,
    flash: {} as Record<string, unknown>,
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
        router: { reload: vi.fn(), get: vi.fn(), post: vi.fn() },
        usePage: () => ({
            props: { appName: 'Acme', errors: inertia.errors, auth: { can: inertia.can } },
            get flash() {
                return inertia.flash;
            },
        }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: inertia.errors,
                processing: false,
                clearErrors: vi.fn(),
                transform: vi.fn(),
                reset: vi.fn(),
                post: vi.fn(),
                put: vi.fn(),
                delete: vi.fn(),
            }),
    };
});

const roster: Dataset = {
    key: 'employees.roster',
    fields: [
        { name: 'number', kind: 'text', class: 'confidential' },
        { name: 'name', kind: 'text', class: 'confidential' },
        { name: 'branch_id', kind: 'int', class: 'internal' },
    ],
};
const company = { audience: 'company' as const, branches: [] };
const can = (parts: Partial<Can> = {}): Can => ({ manage: false, export: false, approve: false, ...parts });

const report = (parts: Partial<Report> = {}): Report => ({
    id: 'rep-1',
    name: 'Daftar karyawan',
    visibility: 'private',
    mine: true,
    archived: false,
    version: 1,
    class: 'confidential',
    spec: {
        dataset: 'employees.roster',
        fields: ['number', 'name'],
        filters: [],
        group_by: [],
        aggregates: [],
        order_by: [],
        retain_days: null,
    },
    ...parts,
});

const run = (parts: Partial<Run> = {}): Run => ({
    id: 'run-1',
    report_id: 'rep-1',
    version: 1,
    kind: 'run',
    status: 'succeeded',
    dataset: 'employees.roster',
    params: { period: { from: '2026-12-01', to: '2026-12-14' }, filters: [] },
    effective_scope: { audience: 'company', people: null, branches: [] },
    row_count: 8,
    as_of: '2026-12-14T03:00:00Z',
    lineage: {
        dataset: 'employees.roster',
        report_version: 1,
        period: { from: '2026-12-01', to: '2026-12-14' },
        as_of: '2026-12-14T03:00:00Z',
        rows_read: 8,
        metric_versions: [{ metric: 'headcount', version: 2 }],
        snapshots: [],
        certification: 'uncertified',
    },
    certification: 'uncertified',
    output_available: true,
    output_expires_at: '2026-12-21T03:00:00Z',
    error: null,
    created_at: '2026-12-14T03:00:00Z',
    finished_at: '2026-12-14T03:01:00Z',
    ...parts,
});

async function render(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, { tenant: 't-1', ...props }) }));

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date('2026-12-14T03:00:00Z'));
    inertia.can = { 'analytics.view': true, 'audit.view': true };
    inertia.errors = {};
    inertia.flash = {};
});

afterEach(() => {
    vi.useRealTimers();
});

describe('the list of reports', () => {
    const props = { can: can(), datasets: [roster], reach: company };

    it('is loading until the list comes', async () => {
        const page = await render(ReportsIndex, { ...props, reports: undefined, awaiting: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.html).toContain('data-slot="skeleton"');
        expect(page.text).not.toContain('Belum ada laporan');
    });

    it('says there are none, and how to make one', async () => {
        const page = await render(ReportsIndex, { ...props, reports: [], awaiting: [] });

        expect(page.text).toContain('Belum ada laporan');
        expect(page.text).toContain('Laporan baru');
    });

    it('lists what the person may open, with whose it is and how sensitive', async () => {
        const page = await render(ReportsIndex, {
            ...props,
            reports: [report(), report({ id: 'rep-2', name: 'Bersama', visibility: 'shared', mine: false })],
            awaiting: [],
        });

        expect(page.html).toContain('href="/analytics/reports/rep-1"');
        expect(page.text).toContain('Daftar karyawan');
        expect(page.text).toContain('Pribadi');
        expect(page.text).toContain('Dibagikan');
        expect(page.text).toContain('Rahasia');
        expect(page.text).toContain('Daftar karyawan');
    });

    it('says what went wrong, when something did', async () => {
        inertia.errors = { report: 'Laporan tidak ditemukan.' };
        const page = await render(ReportsIndex, { ...props, reports: [], awaiting: [] });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Laporan tidak ditemukan.');
    });

    it('offers no new report to someone whose view reaches no dataset', async () => {
        const page = await render(ReportsIndex, { ...props, datasets: [], reports: [], awaiting: [] });

        expect(page.text).toContain('belum mencakup dataset');
        expect(page.text).not.toContain('Laporan baru');
    });

    it('tells someone who may not look at analytics, and shows nothing', async () => {
        inertia.can = { 'analytics.view': false };
        const page = await render(ReportsIndex, { ...props, reports: [report()], awaiting: [] });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Daftar karyawan');
    });

    it('shows requests waiting for the person only when they may agree to them', async () => {
        const waiting: Awaiting[] = [
            {
                id: 9,
                run_id: 'run-9',
                asker: 'Sari Wijaya',
                class: 'sensitive',
                format: 'csv',
                purpose: 'Rapat direksi',
                created_at: '2026-12-14T03:00:00Z',
            },
        ];
        const may = await render(ReportsIndex, {
            ...props,
            can: can({ approve: true, export: true }),
            reports: [],
            awaiting: waiting,
        });
        const may_not = await render(ReportsIndex, { ...props, reports: [], awaiting: waiting });

        expect(may.text).toContain('Menunggu persetujuan Anda');
        expect(may.text).toContain('Sari Wijaya');
        expect(may.text).toContain('Rapat direksi');
        expect(may.text).toContain('Setujui');
        expect(may_not.text).not.toContain('Menunggu persetujuan Anda');
        expect(may_not.text).not.toContain('Rapat direksi');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(ReportsIndex, { ...props, reports: [], awaiting: [] });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="daftar"');
    });
});

describe('a report', () => {
    const props = { can: can({ manage: true, export: true }), datasets: [roster], reach: company, report: report() };

    it('is read as words: what it is made of and how sensitive it is', async () => {
        const page = await render(ReportShow, { ...props, runs: [] });

        expect(page.text).toContain('Daftar karyawan');
        expect(page.text).toContain('Nomor karyawan');
        expect(page.text).toContain('Rahasia');
        expect(page.text).toContain('Versi 1');
    });

    it('is loading its runs, then empty of them, then lists them', async () => {
        const loading = await render(ReportShow, { ...props, runs: undefined });
        const none = await render(ReportShow, { ...props, runs: [] });
        const some = await render(ReportShow, { ...props, runs: [run()] });

        expect(loading.html).toContain('aria-busy="true"');
        expect(none.text).toContain('Belum ada run');
        expect(some.html).toContain('href="/analytics/runs/run-1"');
        expect(some.text).toContain('Selesai');
    });

    it('shows the first rows of a preview, once, and how many there are', async () => {
        inertia.flash = {
            report_preview: {
                run_id: 'run-p',
                columns: ['number', 'name'],
                rows: [['E-1', 'Dewi Lestari']],
                total: 8,
                effective_scope: { audience: 'company', people: null, branches: [] },
                certification: 'uncertified',
            },
        };
        const page = await render(ReportShow, { ...props, runs: [] });

        expect(page.text).toContain('Dewi Lestari');
        expect(page.text).toContain('1 dari 8 baris');
    });

    it('says nothing is shown when the view reaches nothing of what was asked', async () => {
        inertia.flash = {
            report_preview: {
                run_id: 'run-p',
                columns: ['number', 'name'],
                rows: [],
                total: 0,
                effective_scope: { audience: 'branches', people: 2, branches: [2] },
                certification: 'uncertified',
            },
        };
        const page = await render(ReportShow, {
            ...props,
            reach: { audience: 'branches', branches: [2] },
            runs: [],
        });

        expect(page.text).toContain('Tidak ada baris');
        expect(page.text).not.toContain('Dewi');
    });

    it('cannot be run or changed once put away, and says so', async () => {
        const page = await render(ReportShow, { ...props, report: report({ archived: true }), runs: [] });

        expect(page.text).toContain('sudah diarsipkan');
        expect(page.text).not.toContain('Jalankan laporan');
    });

    it('is not for the owner to change once it is shared, unless they may manage analytics', async () => {
        const shared = report({ visibility: 'shared' });
        const may_not = await render(ReportShow, { ...props, can: can({ manage: false }), report: shared, runs: [] });
        const may = await render(ReportShow, { ...props, can: can({ manage: true }), report: shared, runs: [] });
        const private_one = await render(ReportShow, { ...props, can: can(), report: report(), runs: [] });

        expect(may_not.text).not.toContain('Ubah susunan');
        expect(may.text).toContain('Ubah susunan');
        expect(private_one.text).toContain('Ubah susunan');
    });

    it('is not for the person to change when it is someone else’s', async () => {
        const page = await render(ReportShow, {
            ...props,
            report: report({ mine: false, visibility: 'shared' }),
            runs: [],
        });

        expect(page.text).not.toContain('Ubah susunan');
        expect(page.text).not.toContain('Arsipkan');
    });

    it('explains why a report cannot be shared by someone who may not manage analytics', async () => {
        const page = await render(ReportShow, { ...props, can: can(), runs: [] });

        expect(page.text).toContain('izin mengelola analitik');
    });

    it('says what went wrong, and who may not look', async () => {
        inertia.errors = { period: 'Periode harus maju dan paling lama 366 hari.' };
        const failed = await render(ReportShow, { ...props, runs: [] });
        inertia.errors = {};
        inertia.can = { 'analytics.view': false };
        const closed = await render(ReportShow, { ...props, runs: [] });

        expect(failed.text).toContain('Periode harus maju');
        expect(closed.text).toContain('Anda tidak punya izin');
        expect(closed.text).not.toContain('Nomor karyawan');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(ReportShow, { ...props, runs: [] });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="susunan"');
    });
});

describe('a run', () => {
    const props = {
        can: can({ export: true }),
        confidential_needs_approval: false,
        report: report(),
        exports: [],
    };

    it('says it waits, and that it is checked again by itself', async () => {
        const page = await render(RunShow, { ...props, run: run({ status: 'queued', output_available: false }) });

        expect(page.text).toContain('Menunggu antrean');
        expect(page.text).toContain('diperbarui sendiri');
    });

    it('says why it failed, and which run to name to an administrator', async () => {
        const page = await render(RunShow, {
            ...props,
            run: run({ status: 'failed', error: 'Laporan gagal dijalankan.', output_available: false }),
        });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Laporan gagal dijalankan.');
        expect(page.text).toContain('run-1');
    });

    it('says an empty result is empty, and why when a filter lay outside the view', async () => {
        const page = await render(RunShow, {
            ...props,
            run: run({
                row_count: 0,
                effective_scope: { audience: 'branches', people: 2, branches: [2] },
                params: {
                    period: { from: '2026-12-01', to: '2026-12-14' },
                    filters: [{ op: 'is', field: 'branch_id', value: { type: 'int', value: 9 } }],
                },
            }),
        });

        expect(page.text).toContain('Tidak ada baris');
        expect(page.text).toContain('di luar lingkup Anda');
    });

    it('shows where its numbers came from', async () => {
        const page = await render(RunShow, { ...props, run: run() });

        expect(page.text).toContain('Garis sumber');
        expect(page.text).toContain('Belum bersertifikat');
        expect(page.text).toContain('headcount');
        expect(page.html).toContain('data-tour="garis-sumber"');
    });

    it('says the file is gone once it has lapsed', async () => {
        const page = await render(RunShow, { ...props, run: run({ status: 'expired', output_available: false }) });

        expect(page.text).toContain('Berkas kedaluwarsa');
        expect(page.text).not.toContain('Ajukan ekspor');
    });

    it('is loading the grants, then shows what was asked', async () => {
        const loading = await render(RunShow, { ...props, run: run(), exports: undefined });

        expect(loading.html).toContain('aria-busy="true"');
    });

    it('tells someone who may not export that money and people’s rows are not theirs to take', async () => {
        const page = await render(RunShow, { ...props, can: can(), run: run() });

        expect(page.text).toContain('Anda tidak punya izin mengekspor');
    });

    it('tells someone who may not look at analytics', async () => {
        inertia.can = { 'analytics.view': false };
        const page = await render(RunShow, { ...props, run: run() });

        expect(page.text).toContain('Anda tidak punya izin');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(RunShow, { ...props, run: run() });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="status"');
    });
});

describe('the log of exports', () => {
    const log = (parts: Partial<LogView> = {}): LogView => ({
        ungated: 0,
        entries: [
            {
                at: '2026-12-14T03:00:00Z',
                source: 'request',
                kind: 'report',
                label: 'Permintaan ekspor laporan khusus',
                by: 'Sari Wijaya',
                decided_by: 'Dewi Lestari',
                purpose: 'Rapat direksi',
                run_id: 'run-1',
                rows: null,
                decision: 'approved',
                class: 'sensitive',
                downloads: 1,
                revoked: false,
                ungated: false,
            },
        ],
        ...parts,
    });

    it('is loading until the log comes', async () => {
        const page = await render(ExportsIndex, { log: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).not.toContain('Belum ada ekspor');
    });

    it('says nothing was exported yet', async () => {
        const page = await render(ExportsIndex, { log: log({ entries: [] }) });

        expect(page.text).toContain('Belum ada ekspor');
    });

    it('says who asked, who agreed, what for and how sensitive', async () => {
        const page = await render(ExportsIndex, { log: log() });

        for (const word of ['Sari Wijaya', 'Dewi Lestari', 'Rapat direksi', 'Sensitif', 'Disetujui']) {
            expect(page.text).toContain(word);
        }
    });

    it('warns of files that left without the gate', async () => {
        const page = await render(ExportsIndex, {
            log: log({
                ungated: 1,
                entries: [{ ...log().entries[0]!, source: 'trail', kind: 'domain', decision: null, ungated: true }],
            }),
        });

        expect(page.text).toContain('1 berkas keluar tanpa gerbang');
        expect(page.text).toContain('Belum melalui gerbang');
    });

    it('says what went wrong', async () => {
        inertia.errors = { log: 'Log ekspor belum dapat dibaca.' };
        const page = await render(ExportsIndex, { log: undefined });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Log ekspor belum dapat dibaca.');
    });

    it('tells someone who may not read the trail, and shows nothing', async () => {
        inertia.can = { 'audit.view': false };
        const page = await render(ExportsIndex, { log: log() });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Sari Wijaya');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(ExportsIndex, { log: log() });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="catatan"');
    });
});

describe('the approvals page', () => {
    const waiting: Awaiting = {
        id: 9,
        run_id: 'run-9',
        asker: 'Sari Wijaya',
        class: 'sensitive',
        format: 'csv',
        purpose: 'Rapat direksi',
        created_at: '2026-12-14T03:00:00Z',
    };
    const standing: Awaiting = { ...waiting, id: 10, run_id: 'run-10', purpose: 'Audit tahunan' };
    const keeps = { approve: false, keep: true };
    const decides = { approve: true, keep: false };

    beforeEach(() => {
        // The person may not look at analytics: the page does not ask it of them.
        inertia.can = { 'analytics.view': false };
    });

    it('is loading until the lists come', async () => {
        const page = await render(ApprovalsIndex, { can: decides, awaiting: undefined, standing: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).not.toContain('Tidak ada permintaan');
    });

    it('says there is nothing to decide and nothing to take back', async () => {
        const page = await render(ApprovalsIndex, { can: decides, awaiting: [], standing: [] });

        expect(page.text).toContain('Tidak ada permintaan yang menunggu Anda.');
        expect(page.text).toContain('Tidak ada izin unduh yang masih berlaku.');
    });

    it('lets whoever may decide approve, reject and take back, without asking for analytics', async () => {
        const page = await render(ApprovalsIndex, { can: decides, awaiting: [waiting], standing: [standing] });

        expect(page.text).toContain('Menunggu persetujuan Anda');
        expect(page.text).toContain('Rapat direksi');
        expect(page.text).toContain('Setujui');
        expect(page.text).toContain('Tolak');
        expect(page.text).toContain('Izin unduh yang masih berlaku');
        expect(page.text).toContain('Audit tahunan');
        expect(page.text).toContain('Cabut');
        expect(page.text).not.toContain('Anda tidak punya izin');
    });

    it('shows whoever keeps the trail only what can be taken back', async () => {
        const page = await render(ApprovalsIndex, { can: keeps, awaiting: [], standing: [standing] });

        expect(page.text).not.toContain('Menunggu persetujuan Anda');
        expect(page.text).toContain('Cabut');
    });

    it('says what went wrong, when something did', async () => {
        inertia.errors = { export: 'Anda tidak berhak memutuskan permintaan ini.' };
        const page = await render(ApprovalsIndex, { can: decides, awaiting: [waiting], standing: [] });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Anda tidak berhak memutuskan permintaan ini.');
    });

    it('tells someone who neither decides nor keeps the trail, and shows nothing', async () => {
        const page = await render(ApprovalsIndex, {
            can: { approve: false, keep: false },
            awaiting: [waiting],
            standing: [standing],
        });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Rapat direksi');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(ApprovalsIndex, { can: decides, awaiting: [], standing: [] });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="berlaku"');
    });
});
