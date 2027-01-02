/** The page of what a tenant sets about watching access: its four states, its guide, and what it offers. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { WatchLimits, WatchSettings } from '../../types';
import Show from './Show.vue';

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
                put: vi.fn(),
            }),
    };
});

const defaults: WatchSettings = {
    burst_accesses: 30,
    burst_minutes: 10,
    distinct_employees: 50,
    refusals: 3,
    hours_from: 7,
    hours_until: 19,
    weekend_rest: true,
};
const limits: WatchLimits = {
    burst_accesses: [10, 200],
    burst_minutes: [1, 60],
    distinct_employees: [10, 500],
    refusals: [2, 20],
    hours_from: [0, 23],
    hours_until: [1, 24],
};

async function render(props: Record<string, unknown>) {
    const html = (
        await renderToString(
            createSSRApp({ render: () => h(Show as Component, { tenant: 't-1', defaults, limits, ...props }) }),
        )
    ).replace(/<!--.*?-->/g, '');

    return { html, text: html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ') };
}

beforeEach(() => {
    inertia.can = { 'analytics.manage': true };
    inertia.errors = {};
});

describe('the settings of watching access', () => {
    it('is loading until the server has read them', async () => {
        const page = await render({ settings: undefined, customized: false });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.html).toContain('data-slot="skeleton"');
        expect(page.html).not.toContain('type="submit"');
    });

    it("says it uses the code's numbers while nothing was set, and shows them", async () => {
        const page = await render({ settings: defaults, customized: false });

        expect(page.text).toContain('Memakai nilai bawaan');
        expect(page.html).toContain('value="30"');
        expect(page.html).toContain('value="10"');
        expect(page.html).toContain('value="50"');
        expect(page.html).toContain('value="7"');
        expect(page.html).toContain('value="19"');
        expect(page.text).toContain('Pakai nilai bawaan');
    });

    it('shows what the tenant chose, and does not say it uses the defaults', async () => {
        const page = await render({ settings: { ...defaults, burst_accesses: 45, hours_from: 9 }, customized: true });

        expect(page.html).toContain('value="45"');
        expect(page.html).toContain('value="9"');
        expect(page.text).not.toContain('Memakai nilai bawaan');
        expect(page.text).toContain('Nilai bawaan: 30');
    });

    it('says what went wrong, beside the form', async () => {
        inertia.errors = { threshold: 'Ambang harus dalam batas.', hours: 'Jam kerja salah.' };
        const page = await render({ settings: defaults, customized: false });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Ambang harus dalam batas.');
        expect(page.text).toContain('Jam kerja salah.');
    });

    it('tells someone who does not manage analytics, and offers nothing', async () => {
        inertia.can = { 'analytics.view': true };
        const page = await render({ settings: defaults, customized: false });

        expect(page.text).toContain('Anda tidak punya izin mengelola analitik');
        expect(page.text).not.toContain('analytics');
        expect(page.html).not.toContain('type="submit"');
        expect(page.html).not.toContain('<form');
        expect(page.html).not.toContain('value="30"');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render({ settings: defaults, customized: false });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        for (const target of ['lonjakan', 'jam', 'simpan']) {
            expect(page.html, target).toContain(`data-tour="${target}"`);
        }
    });

    it("says in the guide that the code's numbers are where it starts, and what a change touches", async () => {
        const page = await render({ settings: defaults, customized: false });
        const guide = /<ol[^>]*>(.*?)<\/ol>/s.exec(page.html)?.[1] ?? '';

        expect(guide).toContain('nilai bawaan');
        expect(guide).toContain('temuan');
    });
});
