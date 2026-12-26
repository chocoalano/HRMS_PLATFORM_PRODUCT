/** The states of the pages that belong to no domain: signing in, choosing a tenant, and errors. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import ErrorPage from '@/pages/Error.vue';
import Welcome from '@/pages/Welcome.vue';
import Workspaces from '@/pages/Workspaces.vue';

const state = vi.hoisted(() => ({
    choosing: null as string | null,
    props: {} as Record<string, unknown>,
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
        usePage: () => ({ flash: {}, props: state.props }),
    };
});

vi.mock('@/shared/composables/useWorkspace', async () => {
    const { ref } = await import('vue');

    return { useWorkspace: () => ({ choose: vi.fn(), choosing: ref(state.choosing) }) };
});

async function render(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return {
        html,
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

const person = { name: 'Sari Dewi', email: 'sari@example.test' };
const tenants = [
    { id: 'uuid-1', name: 'Maju Jaya', slug: 'maju-jaya' },
    { id: 'uuid-2', name: 'Sentosa', slug: 'sentosa' },
];
const buttons = (html: string) => html.match(/<button[^>]*aria-busy[^>]*>/g) ?? [];

beforeEach(() => {
    state.choosing = null;
    state.props = { appName: 'HRMS', errors: {}, auth: { user: person, tenant: null, can: {} } };
});

describe('signing in', () => {
    it('says why the last attempt did not go through, and only then', async () => {
        const fresh = await render(Welcome, { sign_in_error: null });
        const failed = await render(Welcome, { sign_in_error: 'Akun Anda ditangguhkan.' });

        expect(fresh.text).not.toContain('Belum bisa masuk');
        expect(failed.text).toContain('Belum bisa masuk');
        expect(failed.text).toContain('Akun Anda ditangguhkan.');
    });
});

describe('choosing a tenant', () => {
    it('tells someone with none how to get one', async () => {
        const page = await render(Workspaces, { tenants: [] });

        expect(page.text).toContain('Anda belum memiliki akses ke organisasi mana pun.');
    });

    it('lets no second choice be made while one is on its way', async () => {
        state.choosing = 'uuid-2';
        const [first, second] = buttons((await render(Workspaces, { tenants })).html);

        expect(first).toContain('disabled');
        expect(first).toContain('aria-busy="false"');
        expect(second).toContain('disabled');
        expect(second).toContain('aria-busy="true"');
    });

    it('says why a choice was refused', async () => {
        state.props.errors = { tenant: 'Organisasi itu tidak bisa dipilih.' };
        const page = await render(Workspaces, { tenants });

        expect(page.html).toMatch(/role="alert"[^>]*>\s*Organisasi itu tidak bisa dipilih\./);
    });
});

describe('error pages', () => {
    it.each([
        [401, 'Sesi Anda telah berakhir'],
        [403, 'Anda tidak punya akses'],
        [404, 'Halaman tidak ditemukan'],
        [409, 'Organisasi aktif sudah berganti'],
        [410, 'Sudah tidak tersedia'],
        [419, 'Halaman kedaluwarsa'],
        [429, 'Terlalu banyak permintaan'],
        [500, 'Terjadi kesalahan di sistem'],
        [503, 'Layanan sedang tidak tersedia'],
        [418, 'Terjadi kesalahan'],
    ])('explains %i in words', async (status, heading) => {
        const page = await render(ErrorPage, { error: { status, message: 'internal detail' } });

        expect(page.text).toContain(heading);
        expect(page.text).not.toContain('internal detail');
    });

    it('offers another tenant to someone with none active', async () => {
        const page = await render(ErrorPage, { error: { status: 403, message: '' } });

        expect(page.text).toContain('Pilih organisasi');
    });
});
