/** The four states of every page of the trail, the findings, who holds what, and how long rows are kept. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type {
    DisposableReport,
    Finding,
    LegalHold,
    PrivilegeReport,
    RetentionRule,
    TrailChain,
    TrailEntry,
    TrailPage,
} from '../../types';
import Anomalies from './Anomalies.vue';
import Chain from './Chain.vue';
import Privileges from './Privileges.vue';
import Retention from './Retention.vue';
import Trail from './Trail.vue';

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
        router: { reload: vi.fn(), get: vi.fn(), post: vi.fn() },
        usePage: () => ({
            props: { appName: 'Acme', errors: inertia.errors, auth: { can: inertia.can } },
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

const categories = [
    { value: 'change', label: 'Perubahan' },
    { value: 'export', label: 'Ekspor' },
];
const actions = [{ value: 'employee.updated', label: 'Data karyawan diubah', category: 'change' }];
const filters = {
    actor: '',
    action: '',
    category: '',
    object: '',
    from: '',
    until: '',
    correlation_id: '',
};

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
    inertia.can = { 'audit.view': true, 'audit.manage': true };
    inertia.errors = {};
});

describe('the trail', () => {
    const props = { can: { manage: false }, filters, categories, actions, problem: null };
    const trail = (parts: Partial<TrailPage> = {}): TrailPage => ({ entries: [entry()], next: null, ...parts });

    it('is loading until the rows come', async () => {
        const page = await render(Trail, { ...props, trail: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.html).toContain('data-slot="skeleton"');
        expect(page.text).not.toContain('Tidak ada baris');
    });

    it('says there is nothing, and that a filter may be the reason', async () => {
        const page = await render(Trail, { ...props, trail: trail({ entries: [] }) });

        expect(page.text).toContain('Tidak ada baris');
    });

    it('says what a filter that was in force found nothing of, so it can be cleared', async () => {
        const page = await render(Trail, {
            ...props,
            filters: { ...filters, category: 'export' },
            trail: trail({ entries: [] }),
        });

        expect(page.text).toContain('Tidak ada baris yang cocok dengan penyaring');
        expect(page.text).toContain('Atur ulang');
    });

    it('lists the rows, newest first, in words', async () => {
        const page = await render(Trail, {
            ...props,
            trail: trail({ entries: [entry(), entry({ id: 6, label: 'Data karyawan diekspor', category: 'export' })] }),
        });

        expect(page.text).toContain('Data karyawan diubah');
        expect(page.text).toContain('Data karyawan diekspor');
        expect(page.text).toContain('Auditor Intan');
    });

    it('leads on to older rows by the cursor, and not when there are none', async () => {
        const more = await render(Trail, { ...props, trail: trail({ next: 6 }) });
        const last = await render(Trail, { ...props, trail: trail() });

        expect(more.text).toContain('Muat baris yang lebih lama');
        expect(last.text).not.toContain('Muat baris yang lebih lama');
    });

    it('says what went wrong with the filter, and shows no rows for it', async () => {
        const page = await render(Trail, {
            ...props,
            problem: 'Penyaring jejak audit tidak sah.',
            trail: trail({ entries: [] }),
        });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Penyaring jejak audit tidak sah.');
    });

    it('tells someone who may not read the trail, and shows nothing', async () => {
        inertia.can = { 'audit.view': false };
        const page = await render(Trail, { ...props, trail: trail() });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Data karyawan diubah');
    });

    it('offers corrections to the one who keeps the trail, and says the original stays', async () => {
        const keeper = await render(Trail, { ...props, can: { manage: true }, trail: trail() });
        const reader = await render(Trail, { ...props, trail: trail() });

        expect(keeper.text).toContain('Koreksi');
        expect(keeper.text).toContain('Baris audit tidak pernah diubah atau dihapus');
        expect(reader.text).not.toContain('Koreksi');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(Trail, { ...props, trail: trail() });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="saring"');
        expect(page.html).toContain('data-tour="baris"');
    });
});

describe('the chain of a correlation id', () => {
    const chain = (parts: Partial<TrailChain> = {}): TrailChain => ({
        correlation_id: 'c-1',
        audit: [entry()],
        hops: [
            {
                source: 'outbox',
                name: 'hrms.employees.updated.v1',
                subject: { text: 'E-1', kind: 'employee', id: 1, name: null },
                at: '2026-12-14T05:00:01Z',
                state: 'sent',
                attempts: 1,
            },
        ],
        ...parts,
    });
    const props = { correlation_id: 'c-1' };

    it('is loading until the chain comes', async () => {
        const page = await render(Chain, { ...props, chain: undefined });

        expect(page.html).toContain('aria-busy="true"');
    });

    it('says nothing was found under the id', async () => {
        const page = await render(Chain, { ...props, chain: chain({ audit: [], hops: [] }) });

        expect(page.text).toContain('Tidak ada jejak untuk ID korelasi ini');
    });

    it('shows the rows of the trail and what they caused, in order', async () => {
        const page = await render(Chain, { ...props, chain: chain() });

        expect(page.text).toContain('c-1');
        expect(page.text).toContain('Data karyawan diubah');
        expect(page.text).toContain('hrms.employees.updated.v1');
        expect(page.text).toContain('Event keluar');
        expect(page.text).toContain('Tanpa isi pesan');
    });

    it('says what went wrong', async () => {
        inertia.errors = { chain: 'Rantai belum dapat dibaca.' };
        const page = await render(Chain, { ...props, chain: undefined });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Rantai belum dapat dibaca.');
    });

    it('tells someone who may not read the trail', async () => {
        inertia.can = {};
        const page = await render(Chain, { ...props, chain: chain() });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('hrms.employees.updated.v1');
    });

    it('leads back to the trail, and has a guide and a tour', async () => {
        const page = await render(Chain, { ...props, chain: chain() });

        expect(page.html).toContain('href="/audit/trail"');
        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="rantai"');
    });
});

describe('the findings of unusual access', () => {
    const finding = (parts: Partial<Finding> = {}): Finding => ({
        id: 'fnd-1',
        rule: 'burst',
        rule_label: 'Lonjakan akses',
        actor: { sub: 'sub-eko', name: 'Eko Prasetyo' },
        window_start: '2026-12-14T03:00:00Z',
        window_end: '2026-12-14T03:10:00Z',
        count: 31,
        severity: 'high',
        evidence: 3,
        status: 'open',
        handled_by: null,
        handled_at: null,
        note: null,
        detected_at: '2026-12-14T03:15:00Z',
        ...parts,
    });
    const props = {
        can: { manage: true },
        status: '',
        rules: [{ value: 'burst', label: 'Lonjakan akses', text: '30 baris dalam 10 menit.' }],
    };

    it('is loading until the findings come', async () => {
        const page = await render(Anomalies, { ...props, findings: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).not.toContain('Tidak ada temuan');
    });

    it('says there is none, and that the watch goes on', async () => {
        const page = await render(Anomalies, { ...props, findings: [] });

        expect(page.text).toContain('Tidak ada temuan');
        expect(page.text).toContain('setiap 15 menit');
    });

    it('lists findings with who, what, and how to deal with them, with a note asked for', async () => {
        const page = await render(Anomalies, { ...props, findings: [finding()] });

        expect(page.text).toContain('Eko Prasetyo');
        expect(page.text).toContain('Lonjakan akses');
        expect(page.text).toContain('Akui');
        expect(page.text).toContain('Catatan penanganan');
        expect(page.html).toContain('data-tour="temuan"');
    });

    it('says what the rules are, and that nothing is blocked', async () => {
        const page = await render(Anomalies, { ...props, findings: [] });

        expect(page.text).toContain('30 baris dalam 10 menit');
        expect(page.text).toContain('tidak memblokir akun');
    });

    it('says what went wrong', async () => {
        inertia.errors = { finding: 'Temuan ini sudah ditangani.' };
        const page = await render(Anomalies, { ...props, findings: [finding()] });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Temuan ini sudah ditangani.');
    });

    it('tells someone who may not read the trail', async () => {
        inertia.can = { 'audit.view': false };
        const page = await render(Anomalies, { ...props, findings: [finding()] });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Eko Prasetyo');
    });

    it('lets someone who only reads see the findings and not deal with them', async () => {
        const page = await render(Anomalies, { ...props, can: { manage: false }, findings: [finding()] });

        expect(page.text).toContain('Eko Prasetyo');
        expect(page.text).not.toContain('Akui');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(Anomalies, { ...props, findings: [] });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="status"');
    });
});

describe('who holds what', () => {
    const report = (parts: Partial<PrivilegeReport> = {}): PrivilegeReport => ({
        as_of: '2026-12-14T03:00:00Z',
        lines: [
            {
                permission: 'audit.manage',
                holders: [
                    { name: 'Penjaga Jejak', routes: [{ kind: 'direct', role: null, since: '2026-12-01T03:00:00Z' }] },
                    { name: 'Dewi Lestari', routes: [{ kind: 'role', role: 'hr_manager', since: null }] },
                ],
            },
            { permission: 'payroll.lock', holders: [] },
        ],
        ...parts,
    });

    it('is loading until the report comes', async () => {
        const page = await render(Privileges, { report: undefined });

        expect(page.html).toContain('aria-busy="true"');
    });

    it('says when nobody holds a permission', async () => {
        const page = await render(Privileges, { report: report() });

        expect(page.text).toContain('Belum ada yang memegang izin ini');
    });

    it('marks what was given to a person by name, and says by which role the rest is held', async () => {
        const page = await render(Privileges, { report: report() });

        expect(page.text).toContain('Penjaga Jejak');
        expect(page.text).toContain('Hibah langsung');
        expect(page.text).toContain('Lewat peran Manajer HR');
        expect(page.text).toContain('Mengatur retensi dan legal hold audit');
    });

    it('says since when it is known, and that it is not known otherwise', async () => {
        const page = await render(Privileges, { report: report() });

        expect(page.text).toContain('sejak');
        expect(page.text).toContain('tidak tercatat');
    });

    it('says what went wrong', async () => {
        inertia.errors = { report: 'Laporan belum dapat dibaca.' };
        const page = await render(Privileges, { report: undefined });

        expect(page.html).toContain('role="alert"');
    });

    it('tells someone who may not read the trail', async () => {
        inertia.can = {};
        const page = await render(Privileges, { report: report() });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Penjaga Jejak');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(Privileges, { report: report() });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="izin"');
    });
});

describe('how long rows are kept', () => {
    const rules: RetentionRule[] = [
        {
            category: 'security',
            label: 'Keamanan',
            years: 7,
            set_by: 'Penjaga Jejak',
            updated_at: '2026-12-01T03:00:00Z',
        },
        { category: 'export', label: 'Ekspor', years: null, set_by: null, updated_at: null },
    ];
    const hold: LegalHold = {
        id: 5,
        scope: { kind: 'object', object: 'employee:7' },
        reason: 'Sengketa PHK',
        placed_by: 'Penjaga Jejak',
        placed_at: '2026-12-14T05:00:00Z',
        released: null,
    };
    const disposable = (parts: Partial<DisposableReport> = {}): DisposableReport => ({
        rules: [],
        months: [{ category: 'security', label: 'Keamanan', month: '2015-03', count: 12 }],
        total: 12,
        as_of: '2026-12-14T03:00:00Z',
        ...parts,
    });
    const props = {
        can: { manage: true },
        limits: { min: 5, max: 50 },
        rules,
        holds: [hold],
        disposable: disposable(),
    };

    it('is loading until the rules, holds and report come', async () => {
        const page = await render(Retention, { ...props, rules: undefined, holds: undefined, disposable: undefined });

        expect(page.html).toContain('aria-busy="true"');
    });

    it('says a category has no rule yet and that nothing is counted for it', async () => {
        const page = await render(Retention, props);

        expect(page.text).toContain('Belum diatur');
        expect(page.text).toContain('7 tahun');
    });

    it('says the application deletes nothing, when it tells what could be let go', async () => {
        const page = await render(Retention, props);

        expect(page.text).toContain('Layak dilepas');
        expect(page.text).toContain('Aplikasi ini tidak menghapus baris audit');
        expect(page.text).toContain('prosedur DBA');
        expect(page.text).toContain('12');
        expect(page.text).toContain('Maret 2015');
    });

    it('says nothing could be let go when nothing is', async () => {
        const page = await render(Retention, {
            ...props,
            disposable: disposable({ months: [], total: 0 }),
        });

        expect(page.text).toContain('Belum ada baris yang lewat masa simpan');
    });

    it('lists the holds, with what they keep and why, and offers to lift them to the keeper', async () => {
        const page = await render(Retention, props);

        expect(page.text).toContain('Objek employee:7');
        expect(page.text).toContain('Sengketa PHK');
        expect(page.text).toContain('Lepas penahanan');
        expect(page.text).toContain('Pasang penahanan');
    });

    it('shows a released hold with who let it go and why, and no button for it', async () => {
        const released: LegalHold = {
            ...hold,
            released: { by: 'Penjaga Jejak', at: '2026-12-20T03:00:00Z', reason: 'Perkara selesai' },
        };
        const page = await render(Retention, { ...props, holds: [released] });

        expect(page.text).toContain('Perkara selesai');
        expect(page.text).toContain('Dilepas');
        expect(page.text).not.toContain('Lepas penahanan');
    });

    it('says there is no hold', async () => {
        const page = await render(Retention, { ...props, holds: [] });

        expect(page.text).toContain('Belum ada penahanan');
    });

    it('offers nothing to change to someone who only reads', async () => {
        const page = await render(Retention, { ...props, can: { manage: false } });

        expect(page.text).toContain('Sengketa PHK');
        expect(page.text).not.toContain('Pasang penahanan');
        expect(page.text).not.toContain('Lepas penahanan');
        expect(page.text).not.toContain('Simpan masa simpan');
    });

    it('says what went wrong', async () => {
        inertia.errors = { years: 'Masa simpan jejak audit tidak boleh kurang dari 5 tahun.' };
        const page = await render(Retention, props);

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('tidak boleh kurang dari 5 tahun');
    });

    it('tells someone who may not read the trail', async () => {
        inertia.can = {};
        const page = await render(Retention, props);

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Sengketa PHK');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(Retention, props);

        expect(page.text).toContain('Cara menggunakan halaman ini');
        for (const target of ['masa-simpan', 'layak-dilepas', 'penahanan']) {
            expect(page.html).toContain(`data-tour="${target}"`);
        }
    });
});
