/** What the dashboard shows to someone who may do little or nothing. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { StatusCounts } from '@/domains/employees';
import type { Step } from '../types';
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
        router: { post: vi.fn() },
        usePage: () => ({ flash: {}, props: { appName: 'HRMS', auth: { user: inertia.user, can: inertia.can } } }),
    };
});

const tenant = { name: 'Maju Jaya', slug: 'maju-jaya' };

async function render(counts: StatusCounts | null, start: Step[] = []) {
    const html = await renderToString(createSSRApp({ render: () => h(Dashboard, { tenant, counts, start }) }));

    return html.replace(/<!--.*?-->/g, '');
}

const step = (key: Step['key'], done: boolean, allowed = true, optional = false): Step => ({
    key,
    done,
    allowed,
    optional,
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
