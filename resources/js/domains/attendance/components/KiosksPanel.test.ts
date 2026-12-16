/** What HR is told about a kiosk's token and about faces, as the page shows it. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import FacesPanel from './FacesPanel.vue';
import KiosksPanel from './KiosksPanel.vue';

const page = vi.hoisted(() => ({ flash: {} as Record<string, unknown> }));

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        usePage: () => page,
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: {},
                processing: false,
                clearErrors: vi.fn(),
                setError: vi.fn(),
                reset: vi.fn(),
                post: vi.fn(),
                put: vi.fn(),
                delete: vi.fn(),
            }),
    };
});

const sites = [{ id: 1, name: 'Kantor Pusat' }];
const kiosks = [{ id: 7, name: 'Tablet lobi', site_id: 1, face_policy: 'verify', last_seen: null }];

async function render(component: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(component, props) }));

    return html.replace(/<!--.*?-->/g, '');
}

describe('kiosks', () => {
    it('shows a new token once, with what to do with it', async () => {
        page.flash = { kiosk_token: { id: 7, name: '', token: 'hkd_abc123' } };

        const html = await render(KiosksPanel, { tenant: 't', sites, kiosks, faceProvider: 'stub' });

        expect(html).toContain('hkd_abc123');
        expect(html).toContain('Salin token ini sekarang');
        expect(html).toContain('Tablet lobi');
    });

    it('shows no token when none was just made, and says what each kiosk does', async () => {
        page.flash = {};

        const html = await render(KiosksPanel, { tenant: 't', sites, kiosks, faceProvider: 'stub' });

        expect(html).not.toContain('hkd_');
        expect(html).toContain('mencocokkan wajah');
        expect(html).toContain('belum pernah terhubung');
    });

    it('tells that faces cannot be compared while the server has no provider', async () => {
        page.flash = {};

        const kiosksHtml = await render(KiosksPanel, { tenant: 't', sites, kiosks: [], faceProvider: 'none' });
        const facesHtml = await render(FacesPanel, { tenant: 't', people: [], faces: [], faceProvider: 'none' });

        expect(kiosksHtml).toContain('Pencocokan wajah belum aktif');
        expect(facesHtml).toContain('Penyedia pengenalan wajah belum dipasang');
    });
});

describe('enrolled faces', () => {
    it('lists whose face is kept and never what was kept', async () => {
        page.flash = {};
        const faces = [
            { employee_id: 3, employee: 'Andi', number: 'E-1', provider: 'stub', enrolled_at: '2026-12-14 09:00' },
        ];

        const html = await render(FacesPanel, { tenant: 't', people: [], faces, faceProvider: 'stub' });

        expect(html).toContain('Andi');
        expect(html).toContain('E-1');
        expect(html).toContain('Karyawan ini sudah setuju');
    });
});
