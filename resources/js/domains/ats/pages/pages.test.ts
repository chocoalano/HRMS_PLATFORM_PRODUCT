/** What the requisition pages and their rules say, in each state a person can find them in. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import {
    filledOf,
    filterCounts,
    listFilters,
    narrowed,
    salaryRange,
    statusLabels,
    statusVariant,
} from '../schemas/labels';
import { draftOf, draftProblems, newKey, payloadOf, rangeProblem, rupiahHint, wholeOf } from '../schemas/requisition';
import type { Allowed, Requisition, RequisitionStatus } from '../types/requisition';
import RequisitionPage from './ats/Requisition.vue';
import RequisitionsPage from './ats/Requisitions.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h: draw, reactive } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    draw('a', { href: props.href }, slots.default?.()),
        }),
        usePage: () => ({ flash: {}, props: {} }),
        useForm: (fields: object) =>
            reactive({
                ...fields,
                errors: {},
                processing: false,
                transform: vi.fn(),
                clearErrors: vi.fn(),
                post: vi.fn(),
                put: vi.fn(),
                reset: vi.fn(),
            }),
    };
});

async function show(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/[\s ]+/g, ' ');
}

function requisition(over: Partial<Requisition> = {}): Requisition {
    return {
        id: 1,
        number: 'REQ-2026-0001',
        title: 'Tambahan kasir',
        department_id: null,
        department: null,
        position_title: 'Kasir',
        headcount: 2,
        hired_count: 0,
        reason: 'expansion',
        reason_note: '',
        salary_min: 5_000_000,
        salary_max: 6_000_000,
        target_date: '2027-02-01',
        status: 'draft',
        requester: 'Budi Santoso',
        mine: true,
        progress: null,
        decision_note: null,
        decided_at: null,
        opened_at: null,
        closed_at: null,
        close_reason: null,
        created_at: '2026-12-14T02:00:00Z',
        ...over,
    };
}

const none: Allowed = {
    edit: false,
    submit: false,
    cancel: false,
    open: false,
    hold: false,
    resume: false,
    close: false,
    headcount: false,
    decide: null,
    pipeline: false,
    post: false,
    end_remaining: false,
};

const list = {
    tenant: 't',
    requisitions: [] as Requisition[],
    departments: [],
    today: '2026-12-14',
    linked: true,
    can: { request: true, see_all: false },
};

describe('the list of requisitions', () => {
    it('says how to start when there is none', async () => {
        const page = await show(RequisitionsPage, list);

        expect(page).toContain('Belum ada permintaan');
        expect(page).toContain('Buat permintaan pertama');
    });

    it('warns an account without an employee record, and offers no way to ask without the permission', async () => {
        const unlinked = await show(RequisitionsPage, { ...list, linked: false });
        expect(unlinked).toContain('belum terhubung ke data karyawan');

        const reader = await show(RequisitionsPage, { ...list, can: { request: false, see_all: true } });
        expect(reader).not.toContain('Buat permintaan');
        expect(reader).toContain('Permintaan yang diajukan tampil di sini.');
    });

    it('names each request with its status, pay and target', async () => {
        const page = await show(RequisitionsPage, {
            ...list,
            requisitions: [requisition({ status: 'open', hired_count: 1 })],
            can: { request: true, see_all: true },
        });

        expect(page).toContain('Tambahan kasir');
        expect(page).toContain('Dibuka');
        expect(page).toContain('1 dari 2 orang dipekerjakan');
        expect(page).toContain('Rp 5.000.000 – Rp 6.000.000');
        expect(page).toContain('Budi Santoso');
        // A target is often next year, so the year is said.
        expect(page).toContain('target 1 Februari 2027');
    });
});

describe('one requisition', () => {
    const props = { tenant: 't', departments: [], today: '2026-12-14', posts: [], remaining: 0 };

    it('keeps note of where it was published, for who recruits', async () => {
        const posted = {
            ...props,
            requisition: requisition({ status: 'open' }),
            can: { ...none, post: true, pipeline: true },
            posts: [{ id: 4, channel: 'Bursa kerja', link: 'https://contoh.com/kasir', posted_on: '2026-12-14' }],
        };
        const page = await show(RequisitionPage, posted);

        expect(page).toContain('Publikasi lowongan');
        expect(page).toContain('https://contoh.com/kasir');
        expect(page).toContain('Catat publikasi');
        expect(page).not.toContain('Akhiri semuanya');
        expect(await show(RequisitionPage, { ...posted, can: none })).not.toContain('Publikasi lowongan');
    });

    it('offers to end what still runs for a finished requisition', async () => {
        const page = await show(RequisitionPage, {
            ...props,
            requisition: requisition({ status: 'closed' }),
            can: { ...none, end_remaining: true },
            remaining: 3,
        });

        expect(page).toContain('3 lamaran belum selesai');
        expect(page).toContain('Akhiri semuanya');
        expect(page).not.toContain('Tindakan');
    });

    it('offers only what may be done now', async () => {
        const page = await show(RequisitionPage, {
            ...props,
            requisition: requisition(),
            can: { ...none, submit: true, edit: true, cancel: true },
        });

        expect(page).toContain('Ajukan');
        expect(page).toContain('Ubah draf');
        expect(page).toContain('Belum diajukan.');
        expect(page).not.toContain('Buka rekrutmen');
        expect(page).not.toContain('Setujui');
    });

    it('has no actions for someone who may do nothing, and the answer buttons on their turn', async () => {
        const waiting = requisition({
            status: 'pending',
            progress: {
                state: 'pending',
                level: 1,
                levels: 1,
                with_hr: false,
                with_finance: false,
                note: null,
                due_at: null,
            },
        });
        const reader = await show(RequisitionPage, { ...props, requisition: waiting, can: none });
        expect(reader).toContain('Menunggu atasan');
        expect(reader).not.toContain('Tindakan');

        const approver = await show(RequisitionPage, { ...props, requisition: waiting, can: { ...none, decide: 1 } });
        expect(approver).toContain('Setujui');
        expect(approver).toContain('Tolak');
    });

    it('names the target date with its year', async () => {
        const page = await show(RequisitionPage, { ...props, requisition: requisition(), can: none });

        expect(page).toContain('Tanggal target 1 Februari 2027');
    });

    it('tells why it was closed', async () => {
        const page = await show(RequisitionPage, {
            ...props,
            requisition: requisition({
                status: 'closed',
                closed_at: '2026-12-20T03:00:00Z',
                close_reason: 'Anggaran ditunda',
            }),
            can: none,
        });

        expect(page).toContain('Ditutup');
        expect(page).toContain('Anggaran ditunda');
    });
});

describe('statuses', () => {
    const all = Object.keys(statusLabels) as RequisitionStatus[];

    it('each have a name and sit under one tab besides all', () => {
        expect(all).toHaveLength(9);
        for (const status of all) {
            const under = listFilters.filter((one) => one.statuses?.includes(status));
            expect(under, status).toHaveLength(1);
        }
        expect(statusVariant('rejected')).toBe('destructive');
        expect(statusVariant('open')).toBe('default');
    });

    it('are counted and narrowed by tab and by what is typed', () => {
        const rows = [requisition(), requisition({ id: 2, status: 'open', title: 'Gudang', number: 'REQ-2026-0002' })];

        expect(filterCounts(rows).map((one) => one.count)).toEqual([2, 1, 0, 1, 0]);
        expect(narrowed(rows, 'running', '').map((one) => one.id)).toEqual([2]);
        expect(narrowed(rows, 'all', ' gud ').map((one) => one.id)).toEqual([2]);
        expect(narrowed(rows, 'draft', 'gudang')).toEqual([]);
        expect(filledOf(requisition({ hired_count: 2 }))).toBe('2 dari 2 orang dipekerjakan');
        expect(salaryRange(1_000, 1_000).replace(/ /g, ' ')).toBe('Rp 1.000');
    });
});

describe('the form', () => {
    const sound = {
        ...draftOf(),
        title: 'Kasir',
        position_title: 'Kasir',
        reason: 'expansion',
        salary_min: '5.000.000',
        salary_max: '6000000',
        target_date: '2027-01-01',
    };

    it('finds nothing wrong with a sound draft and sends plain numbers', () => {
        expect(draftProblems(sound, '2026-12-14')).toEqual({});
        expect(payloadOf(sound)).toMatchObject({ salary_min: '5000000', headcount: '1', department_id: null });
        expect(draftOf(requisition({ department_id: 4 })).department_id).toBe('4');
    });

    it('refuses a salary range that is upside down, zero or negative', () => {
        expect(rangeProblem('6000000', '5000000')).toContain('Rentang gaji');
        expect(rangeProblem('0', '5000000')).toContain('Rentang gaji');
        expect(rangeProblem('5000000', '5000000')).toBeNull();
        expect(rangeProblem('', '5000000')).toBeNull();
        expect(draftProblems({ ...sound, salary_min: '-1' }, '2026-12-14').salary_min).toBeDefined();
        expect(wholeOf('1,5')).toBeNull();
        expect(rupiahHint('2500000')?.replace(/ /g, ' ')).toBe('Rp 2.500.000');
        expect(rupiahHint('abc')).toBeUndefined();
    });

    it('asks for a headcount in range, a later date, and words for another reason', () => {
        const problems = draftProblems(
            { ...sound, title: ' ', headcount: '1001', reason: 'other', target_date: '2026-12-13' },
            '2026-12-14',
        );

        expect(Object.keys(problems).sort()).toEqual(['headcount', 'reason_note', 'target_date', 'title']);
        expect(draftProblems(draftOf(), '2026-12-14')).toHaveProperty('reason');
    });

    it('is sent with a key of its own', () => {
        expect(newKey(() => 'k')).toBe('k');
        expect(newKey()).not.toBe(newKey());
    });
});
