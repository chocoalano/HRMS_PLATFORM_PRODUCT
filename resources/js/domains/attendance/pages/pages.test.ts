/** What a person who cannot clock in yet is told, and where each page sends them. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import ReportBranches from '../components/ReportBranches.vue';
import ReportCoverage from '../components/ReportCoverage.vue';
import AttendancePage from './attendance/Index.vue';

const inertia = vi.hoisted(() => ({ can: {} as Record<string, boolean> }));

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
            flash: {},
            props: { auth: { can: inertia.can, user: { email: 'sari@example.test' } }, errors: {} },
        }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({ ...initial, errors: {}, processing: false, clearErrors: vi.fn(), post: vi.fn() }),
    };
});

const own = {
    tenant: 't',
    linked: false,
    places: [],
    date: '2026-12-14',
    next: 'in',
    today: [],
    history: [],
    upcoming: [],
    corrections: [],
    shifts: [],
};

async function render(props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(AttendancePage as Component, props) }));

    return html.replace(/<!--.*?-->/g, '');
}

beforeEach(() => {
    inertia.can = {};
});

describe('my attendance, before it can be used', () => {
    it('names the account to add and points to the steps, when only HR can add it', async () => {
        const page = await render(own);

        expect(page).toContain('sari@example.test');
        expect(page).toContain('Minta HR');
        expect(page).toContain('href="/dashboard"');
        expect(page).not.toContain('href="/employees/create"');
    });

    it('lets someone who may add employees add themselves', async () => {
        inertia.can = { 'employees.create': true };

        const page = await render(own);

        expect(page).toContain('href="/employees/create"');
        expect(page).not.toContain('Minta HR');
    });

    it('sends those who manage attendance to set up a location', async () => {
        const unplaced = { ...own, linked: true };
        expect(await render(unplaced)).not.toContain('href="/attendance/setup"');

        inertia.can = { 'attendance.manage': true };

        expect(await render(unplaced)).toContain('href="/attendance/setup"');
    });
});

describe('attendance reports', () => {
    const show = async (component: Component, props: Record<string, unknown>) =>
        (await renderToString(createSSRApp({ render: () => h(component, props) }))).replace(/<!--.*?-->|<[^>]*>/g, ' ');

    it('names how many days leave someone without a schedule', async () => {
        const day = { date: '2026-12-01', people: 4, scheduled: 3, off: 1, unscheduled: 0 };

        const covered = await show(ReportCoverage, { days: [day] });
        const gaps = await show(ReportCoverage, {
            days: [day, { ...day, date: '2026-12-02', scheduled: 2, unscheduled: 1 }],
        });

        expect(covered).toContain('Semua hari bulan ini sudah terjadwal');
        expect(gaps).toContain('1 hari punya karyawan tanpa jadwal');
    });

    it('sets the branches side by side', async () => {
        const branch = {
            branch: 'Bandung',
            people: 3,
            due: 40,
            present: 36,
            late: 2,
            late_minutes: 25,
            absent: 4,
            rate: 90,
        };

        expect(await show(ReportBranches, { branches: [] })).toContain('Belum ada jadwal yang sudah lewat');
        const page = await show(ReportBranches, { branches: [branch] });
        expect(page).toContain('Bandung');
        expect(page).toContain('90%');
    });
});
