/** The approval inbox: what waits, by when, and the rules HR sets. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { type Component, createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { describeProgress, overdueChoicesFor } from '../schemas/labels';
import InboxPage from './approval-inbox/Index.vue';
import ReportPage from './approval-reports/Index.vue';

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
        router: { get: vi.fn() },
        usePage: () => ({ flash: {}, url: '/approvals', props: { auth: { can: {} }, errors: {} } }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({ ...initial, errors: {}, processing: false, clearErrors: vi.fn(), put: vi.fn() }),
    };
});

async function read(props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(InboxPage as Component, props) }));

    return html
        .replace(/<!--.*?-->/g, '')
        .replace(/<[^>]+>/g, ' ')
        .replace(/\s+/g, ' ');
}

const turn = {
    id: 1,
    subject: 'leave',
    who: 'Budi Santoso',
    title: 'Cuti tahunan Budi Santoso',
    detail: '21–22 Desember 2026',
    level: 1,
    levels: 1,
    asked_at: '2026-12-14T02:00:00Z',
    due_at: '2026-12-15T02:00:00Z',
    overdue: false,
    evidence_url: null,
    decide_url: '/time-off/request-decisions/1',
    checks: [],
    rule_version: 0,
    history: [{ level: 1, who: 'Andi Pratama', approved: null, at: null, note: null }],
};

const rule = {
    subject: 'leave',
    levels: 1,
    department_head: false,
    hr: false,
    finance: false,
    hours: null,
    on_overdue: 'escalate',
    version: 0,
};

async function markup(props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(InboxPage as Component, props) }));

    return html.replace(/\u00a0/g, ' ');
}

describe('the approval inbox', () => {
    it('lets the approver of a sum agree to less, up to what was asked, and no one else', async () => {
        const claim = { ...turn, subject: 'reimbursement', decide_url: '/reimbursements/request-decisions/1' };
        const sum = await markup({ tenant: 't', waiting: [{ ...claim, adjustable: 400000 }], rules: [] });

        expect(sum).toContain('aria-label="Jumlah yang disetujui (Rp)"');
        expect(sum).toContain('placeholder="Jumlah (maks Rp 400.000)"');
        expect(sum).toContain('wajib bila menolak atau menyetujui lebih kecil');

        const leave = await markup({ tenant: 't', waiting: [{ ...turn, adjustable: null }], rules: [] });
        expect(leave).not.toContain('Jumlah yang disetujui');
        expect(leave).toContain('placeholder="Catatan (wajib bila menolak)"');
    });

    it('says by when a turn is to be answered, and which are late', async () => {
        const due = await read({ tenant: 't', waiting: [turn], rules: [] });
        expect(due).toContain('Batas 15 Des 2026');
        expect(due).not.toContain('Lewat batas');

        const late = await read({ tenant: 't', waiting: [{ ...turn, overdue: true }], rules: [] });
        expect(late).toContain('Lewat batas');

        const open = await read({ tenant: 't', waiting: [{ ...turn, due_at: null }], rules: [] });
        expect(open).not.toContain('Batas 15');
    });

    it('tells the approver how the request stood and what was said before', async () => {
        const text = await read({
            tenant: 't',
            rules: [],
            waiting: [
                {
                    ...turn,
                    level: 2,
                    levels: 2,
                    rule_version: 3,
                    checks: [
                        { label: 'Saldo Cuti tahunan', value: '12 hari tersedia, diajukan 1', ok: true },
                        { label: 'Rekan satu atasan yang cuti', value: 'Dewi Anggraini', ok: false },
                    ],
                    history: [
                        {
                            level: 1,
                            who: 'Andi Pratama',
                            approved: true,
                            at: '2026-12-14T03:00:00Z',
                            note: 'Silakan',
                        },
                        { level: 2, who: 'HR', approved: null, at: null, note: null },
                    ],
                },
            ],
        });

        expect(text).toContain('Saldo Cuti tahunan 12 hari tersedia, diajukan 1');
        expect(text).toContain('Perlu dicek');
        expect(text).toContain('Dewi Anggraini');
        expect(text).toContain('Aturan versi 3');
        expect(text).toContain('Andi Pratama menyetujui');
        expect(text).toContain('Silakan');
        expect(text).toContain('Menunggu HR');
    });

    it('lets HR set the hours and what happens when they pass', async () => {
        const text = await read({
            tenant: 't',
            waiting: [],
            rules: [{ ...rule, hours: 24, version: 3 }],
        });

        expect(text).toContain('Setelah atasan, minta juga');
        expect(text).toContain('Kepala departemen');
        expect(text).toContain('Finance');

        expect(text).toContain('Batas waktu per giliran (jam)');
        expect(text).toContain('Saat lewat batas');
        expect(text).toContain('Simpan aturan Cuti');
        expect(text).toContain('Versi 3');
    });

    it('lets whoever decides the other queues say how long they may wait', async () => {
        const text = await read({
            tenant: 't',
            waiting: [],
            rules: [],
            limits: [
                { queue: 'correction', hours: 24 },
                { queue: 'profile_change', hours: null },
            ],
        });

        expect(text).toContain('Batas waktu antrean lain');
        expect(text).toContain('Koreksi absen');
        expect(text).toContain('Perubahan data pribadi');
        expect(text).not.toContain('Tukar shift');

        const none = await read({ tenant: 't', waiting: [], rules: [], limits: [] });
        expect(none).not.toContain('Batas waktu antrean lain');
    });

    it('tells whoever asked by when an answer is due', () => {
        const waiting = {
            state: 'pending' as const,
            level: 1,
            levels: 1,
            with_hr: false,
            with_finance: false,
            note: null,
        };

        expect(describeProgress({ ...waiting, with_finance: true, due_at: null })).toBe('Menunggu Finance');

        expect(describeProgress({ ...waiting, due_at: null })).toBe('Menunggu atasan');
        expect(describeProgress({ ...waiting, due_at: '2026-12-15T02:00:00Z' })).toContain(
            'Menunggu atasan (batas 15 Des 2026',
        );
    });
});

const report = {
    pending: 3,
    ages: [1, 1, 1, 0],
    queues: [
        { approver: 'Andi Pratama', waiting: 2, overdue: 1, oldest_days: 4 },
        { approver: null, waiting: 1, overdue: 0, oldest_days: 0 },
    ],
    unowned: [{ title: 'Lembur 3 jam', who: 'Citra Dewi', asked_at: '2026-12-14T02:00:00Z' }],
    delegated: [{ title: 'Lembur 2 jam', who: 'Budi', approver: 'Citra Dewi', standing_in_for: 'Andi Pratama' }],
    rejections: [{ title: 'Cuti 1 hari', who: 'Budi', note: 'Sedang tutup buku', at: '2026-12-14T03:00:00Z' }],
    speed: [{ subject: 'overtime', version: 2, decided: 4, average_hours: 1.5 }],
};

async function reported(props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(ReportPage as Component, props) }));

    return html
        .replace(/<!--.*?-->/g, '')
        .replace(/<[^>]+>/g, ' ')
        .replace(/\s+/g, ' ');
}

describe('what may happen when a turn runs out of time', () => {
    it('never promises an automatic yes that nothing carries out', () => {
        expect(overdueChoicesFor('requisition').map((one) => one.value)).toEqual(['escalate']);
        expect(overdueChoicesFor('leave').map((one) => one.value)).toEqual(['escalate', 'approve']);
    });

    it('is said of recruitment requests too, on the page that lists what waits', async () => {
        const page = await read({ tenant: 't', waiting: [], rules: [] });

        expect(page).toContain('kasbon, permintaan tenaga kerja, dan offer yang menunggu keputusan Anda');
    });
});

describe('the approval report', () => {
    it('says who holds what and how long answers took', async () => {
        const text = await reported({ report, days: 90 });

        for (const part of [
            '3 menunggu',
            'Andi Pratama',
            'HR',
            'Citra Dewi',
            'menggantikan Andi Pratama',
            'Sedang tutup buku',
            'Lembur',
            'Aturan versi 2',
            '1,5 jam',
        ]) {
            expect(text).toContain(part);
        }
    });

    it('says so when there is nothing to tell', async () => {
        const nothing = {
            pending: 0,
            ages: [0, 0, 0, 0],
            queues: [],
            unowned: [],
            delegated: [],
            rejections: [],
            speed: [],
        };

        const text = await reported({ report: nothing, days: 90 });

        expect(text).toContain('Tidak ada pengajuan yang menunggu');
        expect(text).toContain('Belum ada penolakan');
    });
});
