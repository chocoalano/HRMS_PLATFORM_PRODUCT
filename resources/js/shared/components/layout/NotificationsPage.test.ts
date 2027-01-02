/** What the bell's page says, with something waiting and with nothing. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import Notifications from '@/pages/Notifications.vue';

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
        router: { put: vi.fn(), post: vi.fn(), visit: vi.fn() },
        useForm: (initial: Record<string, unknown>) => ({ ...initial, errors: {}, processing: false, put: vi.fn() }),
        usePage: () => ({ flash: {}, props: { auth: { can: {} }, errors: {} } }),
    };
});

async function text(data: (typeof waiting)[], more: Record<string, unknown> = {}) {
    const notifications = { data, prev_page_url: null, next_page_url: null, total: data.length, from: 1, to: 1 };
    const props = { tenant: 't', notifications, email: true, company: null, ...more };
    const html = await renderToString(createSSRApp({ render: () => h(Notifications, props) }));

    return html
        .replace(/<!--.*?-->/g, '')
        .replace(/<[^>]+>/g, ' ')
        .replace(/\s+/g, ' ');
}

const waiting = {
    id: 1,
    title: 'Kontrak Sari Dewi (E-001) berakhir 31-12-2026, 7 hari lagi.',
    link: '/employees/1',
    read: false,
    important: false,
    created_at: '2026-12-24T00:00:00Z',
};

const templates = ['approvals', 'decisions', 'announcements', 'attendance', 'other'].map((kind) => ({
    kind,
    important: false,
    subject: null,
    intro: null,
}));

describe('the notifications page', () => {
    it('lists what is waiting and offers to mark it read', async () => {
        const shown = await text([waiting]);

        for (const part of ['Cara menggunakan halaman ini', 'Sari Dewi', 'Baru', 'Buka', 'Tandai semua dibaca']) {
            expect(shown).toContain(part);
        }
    });

    it('offers nothing to mark when everything is read', async () => {
        const shown = await text([{ ...waiting, read: true }]);

        expect(shown).not.toContain('Tandai semua dibaca');
        expect(shown).not.toContain('Baru');
    });

    it('says an empty bell is empty', async () => {
        const shown = await text([]);

        expect(shown).toContain('Belum ada notifikasi');
        expect(shown).toContain('30, 14, 7, dan 1 hari sebelum harinya');
        expect(shown).toContain('kontrak kerja juga 90 dan 60 hari sebelumnya');
    });

    it('lets everyone choose whether to be emailed, and only that', async () => {
        const shown = await text([]);

        expect(shown).toContain('Kirim juga ke email saya');
        expect(shown).not.toContain('Email perusahaan');
    });

    it('shows a keeper what is emailed and what could not go', async () => {
        const failed = [{ id: 3, name: 'Budi Santoso', title: 'Menunggu Anda', error: 'Ditolak.', attempts: 5 }];
        const stats = { notices: 8, read: 6, queued: 0, sent: 5, failed: 1, suppressed: 2 };

        const shown = await text([], {
            company: { kinds: ['approvals'], closing: null, failed, stats, templates },
        });

        expect(shown).toContain('Email perusahaan');
        expect(shown).toContain('Persetujuan yang menunggu');
        expect(shown).toContain('Salam penutup');
        expect(shown).toContain('Budi Santoso');
        expect(shown).toContain('Kirim ulang semua');
        expect(shown).toContain('8 pemberitahuan, 75% sudah dibaca');
        expect(shown).toContain('5 terkirim, 1 gagal, 2 ditahan, 0 antre');
    });

    it('marks what the company calls important', async () => {
        expect(await text([waiting])).not.toContain('Penting');
        expect(await text([{ ...waiting, important: true }])).toContain('Penting');
    });

    it('lets a keeper word each kind of email', async () => {
        const stats = { notices: 0, read: 0, queued: 0, sent: 0, failed: 0, suppressed: 0 };
        const shown = await text([], { company: { kinds: [], closing: null, failed: [], stats, templates } });

        for (const part of ['Prioritas dan templat', 'Tandai penting', 'Judul email', 'Kalimat pembuka', '{judul}']) {
            expect(shown).toContain(part);
        }
    });

    it('says when no email has failed', async () => {
        const stats = { notices: 0, read: 0, queued: 0, sent: 0, failed: 0, suppressed: 0 };
        const shown = await text([], { company: { kinds: [], closing: null, failed: [], stats, templates } });

        expect(shown).toContain('Tidak ada email yang gagal');
        expect(shown).not.toContain('Kirim ulang');
    });
});
