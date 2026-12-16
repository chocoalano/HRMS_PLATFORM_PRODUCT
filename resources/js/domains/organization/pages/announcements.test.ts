/** What the announcements page says to those who read and to those who write. */
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { DEFAULT_TIME_ZONE, setTimeZone } from '@/shared/lib/format';
import AnnouncementForm from '../components/AnnouncementForm.vue';
import { localParts, scheduledInstant } from '../schemas/schedule';
import type { ManagedAnnouncement, MyAnnouncement } from '../types';
import AnnouncementsPage from './announcements/Index.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, reactive } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        usePage: () => ({ flash: {}, props: { auth: { can: {} }, errors: {} } }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: {},
                processing: false,
                clearErrors: vi.fn(),
                transform: vi.fn().mockReturnThis(),
                post: vi.fn(),
                put: vi.fn(),
                delete: vi.fn(),
            }),
    };
});

async function render(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return html
        .replace(/<!--.*?-->/g, '')
        .replace(/<[^>]+>/g, ' ')
        .replace(/\s+/g, ' ');
}

const mine: MyAnnouncement = {
    id: 1,
    title: 'Libur bersama',
    body: 'Kantor libur hari Jumat.',
    version: 1,
    published_at: '2026-12-14T02:00:00Z',
    read: false,
    attachment: null,
    poll: null,
};
const managed: ManagedAnnouncement = {
    id: 1,
    title: 'Libur bersama',
    body: 'Kantor libur hari Jumat.',
    audience: 'department',
    branch_id: null,
    department: 'IT',
    version: 1,
    status: 'published',
    published_at: '2026-12-14T02:00:00Z',
    audience_count: 3,
    readers: [{ name: 'Budi Santoso', read_at: '2026-12-14T03:00:00Z' }],
    attachment: null,
    poll: null,
    publish_at: null,
};
const poll = { question: 'Hari outing?', options: ['Jumat', 'Sabtu'], choice: null, results: null };
const empty = {
    tenant: 't',
    linked: true,
    mine: [],
    managed: [],
    departments: ['IT'],
    branches: [],
    can: { manage: false },
};

describe('announcements', () => {
    it('says when there is nothing, and offers no writing to a reader', async () => {
        const text = await render(AnnouncementsPage, empty);

        expect(text).toContain('Belum ada pengumuman');
        expect(text).not.toContain('Tulis pengumuman');
    });

    it('asks an unread one to be marked', async () => {
        const unread = await render(AnnouncementsPage, { ...empty, mine: [mine] });
        const read = await render(AnnouncementsPage, { ...empty, mine: [{ ...mine, read: true }] });

        expect(unread).toContain('Kantor libur hari Jumat.');
        expect(unread).toContain('Tandai sudah dibaca');
        expect(read).not.toContain('Tandai sudah dibaca');
    });

    it('shows a keeper who it is for and who has read it', async () => {
        const text = await render(AnnouncementsPage, { ...empty, managed: [managed], can: { manage: true } });

        expect(text).toContain('Tulis pengumuman');
        expect(text).toContain('Departemen IT');
        expect(text).toContain('Dibaca 1 dari 3 orang');
        expect(text).toContain('Budi Santoso');
        expect(text).toContain('Tarik');
        expect(text).not.toContain('Terbitkan');
    });

    it('offers a draft to be published', async () => {
        const draft = { ...managed, status: 'draft', published_at: null, readers: [] };

        const text = await render(AnnouncementsPage, { ...empty, managed: [draft], can: { manage: true } });

        expect(text).toContain('Draf');
        expect(text).toContain('Terbitkan');
    });

    it('tells an account with no record why nothing is addressed to it', async () => {
        const text = await render(AnnouncementsPage, { ...empty, linked: false });

        expect(text).toContain('belum terhubung ke data karyawan');
    });

    it('asks a reader to choose before showing any count', async () => {
        const text = await render(AnnouncementsPage, { ...empty, mine: [{ ...mine, poll }] });

        expect(text).toContain('Hari outing?');
        expect(text).toContain('Jumat');
        expect(text).toContain('Kirim pilihan');
        expect(text).not.toContain('suara');
    });

    it('shows the count once the reader has voted', async () => {
        const voted = { ...poll, choice: 0, results: [2, 1] };

        const text = await render(AnnouncementsPage, { ...empty, mine: [{ ...mine, poll: voted }] });

        expect(text).toContain('2 suara (67%)');
        expect(text).toContain('1 suara (33%)');
        expect(text).toContain('Ganti pilihan');
    });

    it('shows a keeper the votes without asking for one', async () => {
        const counted = { ...managed, poll: { ...poll, results: [0, 0] } };

        const text = await render(AnnouncementsPage, { ...empty, managed: [counted], can: { manage: true } });

        expect(text).toContain('0 suara (0%)');
        expect(text).not.toContain('Kirim pilihan');
    });

    it('offers the attachment by its name', async () => {
        const text = await render(AnnouncementsPage, { ...empty, mine: [{ ...mine, attachment: 'jadwal.pdf' }] });

        expect(text).toContain('Unduh jadwal.pdf');
    });

    it('says when a waiting one will go out', async () => {
        const waiting: ManagedAnnouncement = {
            ...managed,
            status: 'scheduled',
            published_at: null,
            publish_at: '2026-12-16T01:00:00Z',
            readers: [],
        };

        const text = await render(AnnouncementsPage, { ...empty, managed: [waiting], can: { manage: true } });

        expect(text).toContain('Terjadwal');
        expect(text).toContain('Terbit otomatis');
    });

    it('lets one being written carry a file, a poll and a time to go out', async () => {
        const text = await render(AnnouncementForm, { tenant: 't', one: null, departments: ['IT'], branches: [] });

        expect(text).toContain('Lampiran');
        expect(text).toContain('Pertanyaan polling');
        expect(text).toContain('Pilihan jawaban');
        expect(text).toContain('Jadwalkan terbit');
    });

    it('will not let a published poll be rewritten', async () => {
        const published: ManagedAnnouncement = { ...managed, poll: { ...poll, results: [1, 0] } };

        const text = await render(AnnouncementForm, { tenant: 't', one: published, departments: [], branches: [] });

        expect(text).toContain('Polling tidak bisa diubah setelah terbit');
        expect(text).not.toContain('Pertanyaan polling');
        expect(text).not.toContain('Jadwalkan terbit');
    });
});

describe('the time an announcement goes out', () => {
    afterEach(() => setTimeZone(DEFAULT_TIME_ZONE));

    it('is what the company’s clock says, sent as one instant, whatever the browser’s zone is', () => {
        const instant = scheduledInstant('2026-12-16', '08:00');

        expect(instant).toBe('2026-12-16T01:00:00.000Z');
        expect(localParts(instant)).toEqual({ date: '2026-12-16', time: '08:00' });

        setTimeZone('Asia/Jayapura');
        expect(scheduledInstant('2026-12-16', '08:00')).toBe('2026-12-15T23:00:00.000Z');
        expect(localParts('2026-12-15T23:00:00.000Z')).toEqual({ date: '2026-12-16', time: '08:00' });
    });

    it('is nothing until both are chosen', () => {
        expect(scheduledInstant('2026-12-16', '')).toBe('');
        expect(scheduledInstant('', '08:00')).toBe('');
        expect(localParts(null)).toEqual({ date: '', time: '' });
    });
});
