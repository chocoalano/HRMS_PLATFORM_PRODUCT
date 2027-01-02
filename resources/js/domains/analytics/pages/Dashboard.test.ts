/** What the dashboard shows to someone who may do little or nothing. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { StatusCounts } from '@/domains/employees';
import type { Board, Card, Step } from '../types';
import Dashboard from './Dashboard.vue';

const inertia = vi.hoisted(() => ({
    can: {} as Record<string, boolean>,
    user: null as { name: string; email: string } | null,
}));

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    h('a', { href: props.href }, slots.default?.()),
        }),
        router: { post: vi.fn(), get: vi.fn() },
        usePage: () => ({ flash: {}, props: { appName: 'Acme', auth: { user: inertia.user, can: inertia.can } } }),
    };
});

const tenant = { name: 'Maju Jaya', slug: 'maju-jaya' };

async function render(counts: StatusCounts | null, start: Step[] = [], extra: Record<string, unknown> = {}) {
    const html = await renderToString(
        createSSRApp({ render: () => h(Dashboard, { tenant, counts, start, ...extra }) }),
    );

    return html.replace(/<!--.*?-->/g, '');
}

const step = (key: Step['key'], done: boolean, allowed = true, optional = false): Step => ({
    key,
    done,
    allowed,
    optional,
});

beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(2026, 11, 14, 10, 0, 0));
});

afterEach(() => {
    vi.useRealTimers();
});

describe('dashboard', () => {
    beforeEach(() => {
        inertia.can = {};
        inertia.user = null;
    });

    it('says what to do when there is nothing the person may open', async () => {
        const html = await render(null);

        expect(html).toContain('Belum ada menu yang bisa Anda buka');
        expect(html).not.toContain('href="/employees"');
    });

    it('shows no employee figures to someone who may not see employees', async () => {
        inertia.can = { 'self.view': true };
        const html = await render(null);

        expect(html).toContain('Profil saya');
        expect(html).not.toContain('Tidak aktif');
        expect(html).not.toContain('href="/employees"');
    });

    it('shows figures and shortcuts to someone who may', async () => {
        inertia.can = { 'employees.view': true };
        const html = await render({ all: 3, active: 2, inactive: 1, terminated: 0, resigned: 0, incoming: 0 });

        expect(html).toContain('href="/employees"');
        expect(html).toContain('Tidak aktif');
    });

    it('leads someone setting up through what is left, counting only what is needed', async () => {
        const html = await render(null, [
            step('roles', true),
            step('structure', false, true, true),
            step('employees', false),
            step('sites', false),
        ]);

        expect(html).toContain('Mulai di sini');
        expect(html).toContain('1 dari 3 selesai');
        expect(html).toContain('href="/employees/create"');
        expect(html).toContain('href="/attendance/setup"');
        expect(html).toContain('Pilihan');
        // What is done offers nothing more to do.
        expect(html).not.toContain('href="/people"');
    });

    it('says who can do a step the person may not, and which email to give them', async () => {
        inertia.user = { name: 'Budi', email: 'budi@example.test' };
        const html = await render(null, [step('linked', false, false), step('my_site', false, false)]);

        expect(html).toContain('budi@example.test');
        expect(html).toContain('Minta HR');
        expect(html).not.toContain('href="/employees/create"');
        expect(html).not.toContain('href="/attendance/setup"');
    });

    it('locks a setup step until the person holds the role for it', async () => {
        const html = await render(null, [step('roles', false), step('employees', false, false)]);

        expect(html).toContain('href="/people"');
        expect(html).toContain('Terbuka setelah Anda punya peran HR');
        expect(html).not.toContain('href="/employees/create"');
    });

    it('goes away once everything needed is done', async () => {
        const html = await render(null, [step('linked', true), step('shifts', false, true, true)]);

        expect(html).not.toContain('Mulai di sini');
    });

    it('lets an employee ask for things straight away', async () => {
        inertia.can = { 'self.view': true };
        const html = await render(null);

        for (const [label, href] of [
            ['Ajukan cuti', '/time-off'],
            ['Ajukan lembur', '/overtime'],
            ['Koreksi absen', '/attendance'],
            ['Ubah data pribadi', '/profile'],
        ]) {
            expect(html).toContain(label);
            expect(html).toContain(`href="${href}"`);
        }
    });

    it('offers no requests to someone without a record of their own', async () => {
        inertia.can = { 'employees.view': true };

        expect(await render(null)).not.toContain('Ajukan cuti');
    });

    it('guides the reader', async () => {
        expect(await render(null)).toContain('Cara menggunakan halaman ini');
    });
});

const board = (parts: Partial<Board> = {}): Board => ({
    persona: 'hr',
    offered: ['hr', 'executive'],
    audience: 'company',
    period: { from: '2026-12-01', to: '2026-12-14' },
    ...parts,
});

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
        trend: ['01', '02', '03'].map((month, at) => ({ month: `2026-${month}`, value: at + 3 })),
        as_of: '2026-12-14T03:00:00Z',
        source: { dataset: 'employees.roster', rows: 8, snapshot: null },
    },
    ...parts,
});

describe('the figures of the organization on the dashboard', () => {
    beforeEach(() => {
        inertia.can = { 'employees.view': true, 'analytics.view': true };
    });

    it('keeps the counts and the first steps where they were, and adds the cards after them', async () => {
        const html = await render(
            { all: 3, active: 2, inactive: 1, terminated: 0, resigned: 0, incoming: 0 },
            [step('structure', false, true, true), step('employees', false)],
            { board: board(), cards: [card()] },
        );

        expect(html).toContain('Mulai di sini');
        expect(html).toContain('Tidak aktif');
        expect(html).toContain('id="angka-organisasi"');
        const at = (target: string) => html.indexOf(`data-tour="${target}"`);
        expect(at('mulai')).toBeGreaterThan(-1);
        expect(at('mulai')).toBeLessThan(at('angka'));
        expect(at('angka')).toBeLessThan(at('metrik'));
        expect(at('metrik')).toBeLessThan(at('pintasan'));
        expect(html).toContain('data-metric="headcount"');
        expect(html).toContain('5 orang');
        expect(html).toContain('Belum tersertifikasi');
    });

    it('says what the cards are for, over which days, and lets the person pick among the views offered', async () => {
        const html = await render(null, [], { board: board(), cards: [card()] });

        expect(html).toContain('Angka Eksekutif ditambah cuti');
        expect(html).toContain('seluruh perusahaan');
        expect(html).toContain('Tiap kartu menyebut periodenya sendiri');
        expect(html).toContain('kartu keterlambatan dan ketidakhadiran dihitung sampai kemarin');
        expect(html).not.toContain('Dihitung dari seluruh perusahaan, 1 Des 2026');
        expect(html).toContain('role="tablist"');
        expect(html).toContain('Eksekutif');
        expect(html).toContain('HR');
        expect(html).toContain('href="/analytics/catalog"');
    });

    it('offers no choice when there is only one view', async () => {
        const html = await render(null, [], {
            board: board({ persona: 'manager', offered: ['manager'] }),
            cards: [card()],
        });

        expect(html).not.toContain('role="tablist"');
        expect(html).toContain('Angka tim atau departemen');
    });

    it('is loading until the cards come', async () => {
        const html = await render(null, [], { board: board() });

        expect(html).toContain('aria-busy="true"');
        expect(html).toContain('Memuat angka organisasi');
        expect(html).not.toContain('data-metric=');
    });

    it('says there is nothing to show, and why', async () => {
        const html = await render(null, [], {
            board: board({ persona: null, offered: [], audience: 'own' }),
            cards: [],
        });

        expect(html).toContain('Belum ada angka untuk tampilan Anda');
        expect(html).toContain('disertifikasi');
    });

    it('shows a card that broke as a card that says so, and the rest as they are', async () => {
        const html = await render(null, [], {
            board: board(),
            cards: [
                card(),
                card({ metric: 'late_rate', name: 'Tingkat keterlambatan', state: 'failed', figure: null }),
            ],
        });

        expect(html).toContain('data-state="failed"');
        expect(html).toContain('Angka ini gagal dimuat');
        expect(html).toContain('5 orang');
        expect(html).not.toContain('Semua metrik gagal dibaca');
    });

    it('says when every card broke', async () => {
        const html = await render(null, [], {
            board: board(),
            cards: [card({ state: 'failed', figure: null })],
        });

        expect(html).toContain('Semua metrik gagal dibaca');
    });

    it('says the person may not look, rather than showing nothing', async () => {
        inertia.can = { 'self.view': true };
        const html = await render(null, [], { board: null, cards: [] });

        expect(html).toContain('Anda belum punya izin melihat angka analitik');
        expect(html).not.toContain('data-metric=');
        expect(html).not.toContain('href="/analytics/catalog"');
    });

    it('shows no board at all to a server that did not send one', async () => {
        const html = await render(null);

        expect(html).not.toContain('Angka organisasi');
    });

    it('marks its figures for the tour', async () => {
        const html = await render(null, [], { board: board(), cards: [card()] });

        expect(html).toContain('data-tour="metrik"');
        expect(html).toContain('data-tour="persona"');
    });
});
