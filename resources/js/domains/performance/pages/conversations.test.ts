/** 1-on-1, action items, feedback and kudos: what the pages show, and what their forms send. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { useFeedbackForm, useRemoval } from '../composables/useFeedback';
import { useActionItems, useMeetingContent, useMeetingStatus, useScheduler } from '../composables/useMeetings';
import { actionProblems, feedbackProblems, meetingDay, meetingProblems, validTime } from '../schemas/performance';
import type { ActionItem, Feedback, Meeting } from '../types/performance';
import FeedbackPage from './performance/Feedback.vue';
import KudosPage from './performance/Kudos.vue';
import MeetingPage from './performance/Meeting.vue';
import OneOnOnesPage from './performance/OneOnOnes.vue';

const sent = vi.hoisted(() => [] as { verb: string; url: string; data: Record<string, unknown> }[]);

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
        router: {
            get: (url: string) => sent.push({ verb: 'get', url, data: {} }),
            put: (url: string, data: Record<string, unknown>) => sent.push({ verb: 'put', url, data }),
            delete: (url: string, options: { data: Record<string, unknown> }) =>
                sent.push({ verb: 'delete', url, data: options.data }),
        },
        usePage: () => ({ flash: {}, props: {} }),
        useForm: (fields: Record<string, unknown>) => {
            let shape = (data: Record<string, unknown>) => data;
            const form: Record<string, any> = reactive({
                ...fields,
                errors: {},
                processing: false,
                clearErrors: vi.fn(),
                transform(next: typeof shape) {
                    shape = next;

                    return form;
                },
            });
            const send = (verb: string) => (url: string) => {
                const data = Object.fromEntries(Object.keys(fields).map((key) => [key, form[key]]));
                sent.push({ verb, url, data: shape(data) });
            };
            form.post = send('post');
            form.put = send('put');

            return form;
        },
    };
});

async function text(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/\s+/g, ' ');
}

const meeting: Meeting = {
    id: 7,
    side: 'manager',
    manager: { id: 2, name: 'Andi Pratama' },
    report: { id: 1, name: 'Budi Santoso' },
    scheduled_on: '2026-12-16',
    scheduled_time: '09:30',
    status: 'planned',
    agenda: 'Target kuartal',
    shared_notes: '',
    revision: 3,
    writable: true,
    paired: true,
};

const item: ActionItem = {
    id: 5,
    meeting_id: 7,
    owner_id: 1,
    owner: 'Budi Santoso',
    mine: false,
    title: 'Siapkan laporan',
    due_on: '2026-12-15',
    status: 'open',
    done_on: null,
    overdue: true,
};

const piece: Feedback = {
    id: 3,
    author: 'Citra Ayu',
    recipient: 'Budi Santoso',
    visibility: 'recipient',
    body: 'Terima kasih sudah membantu',
    given_on: '2026-12-14',
    removable: false,
};

beforeEach(() => void sent.splice(0));

describe('meeting pages', () => {
    const shown = { tenant: 't', today: '2026-12-16', meeting, actions: [item] };

    it('gives the manager a private note and says who reads each part', async () => {
        const page = await text(MeetingPage, { ...shown, private_notes: '' });

        expect(page).toContain('1-on-1 dengan Budi Santoso');
        expect(page).toContain('Catatan pribadi');
        expect(page).toContain('Budi Santoso, HR, dan atasan lain tidak bisa membacanya');
        expect(page).toContain('Siapkan laporan');
        expect(page).toContain('Lewat tenggat');
        expect(page).toContain('Simpan catatan');
    });

    it('shows the report no sign of a private note', async () => {
        const page = await text(MeetingPage, {
            ...shown,
            meeting: { ...meeting, side: 'report' },
            private_notes: null,
        });

        expect(page).toContain('1-on-1 dengan Andi Pratama');
        expect(page).not.toContain('Catatan pribadi');
    });

    it('offers nothing to write once the two are no longer manager and report', async () => {
        const page = await text(MeetingPage, {
            ...shown,
            meeting: { ...meeting, writable: false, paired: false },
            private_notes: '',
        });

        expect(page).toContain('tinggal dibaca');
        expect(page).not.toContain('Action item baru');
        expect(page).not.toMatch(/Simpan catatan(?! pribadi)/);
        expect(page).toContain('Selesai');
    });

    it('lists meetings and what the person still owes, and offers to schedule only with someone', async () => {
        const rows = [
            {
                id: 7,
                with: 'Budi Santoso',
                side: 'manager',
                scheduled_on: '2026-12-16',
                scheduled_time: null,
                status: 'planned',
                open_actions: 2,
            },
        ];
        const props = { tenant: 't', has_record: true, today: '2026-12-14', meetings: rows, actions: [item] };
        const page = await text(OneOnOnesPage, {
            ...props,
            counterparts: [{ id: 1, name: 'Budi Santoso', number: 'E-1', side: 'manager' }],
        });

        expect(page).toContain('Jadwalkan 1-on-1');
        expect(page).toContain('Action item saya');
        expect(page).toContain('2 action item');
        expect(page).toContain('bawahan Anda');
        const alone = await text(OneOnOnesPage, { ...props, meetings: [], actions: [], counterparts: [] });
        expect(alone).not.toContain('Jadwalkan 1-on-1');
        expect(alone).toContain('Belum ada pertemuan');
    });
});

describe('feedback pages', () => {
    const props = { tenant: 't', has_record: true, next: null, older: false, recipients: [] };

    it('says who may read each piece, and offers the team list only to a manager', async () => {
        const page = await text(FeedbackPage, { ...props, has_reports: false, tab: 'received', items: [piece] });

        expect(page).toContain('Hanya penerima');
        expect(page).toContain('Terima kasih sudah membantu');
        expect(page).not.toContain('Tim saya');
        expect(page).not.toContain('Hapus dari');
        const manager = await text(FeedbackPage, { ...props, has_reports: true, tab: 'team', items: [] });
        expect(manager).toContain('Tim saya');
    });

    it('shows the kudos wall with a way back to older ones', async () => {
        const page = await text(KudosPage, {
            ...props,
            next: 3,
            items: [{ ...piece, visibility: 'company', body: 'Hebat', removable: true }],
        });

        expect(page).toContain('Hebat');
        expect(page).toContain('Lihat yang lebih lama');
    });
});

describe('conversation forms', () => {
    it('checks a meeting before it is sent', () => {
        const scheduler = useScheduler('t');
        scheduler.ask(1);
        scheduler.form.scheduled_time = '25:00';
        scheduler.save();
        expect(sent).toEqual([]);
        expect(scheduler.errorOf('scheduled_on')).toBe('Isi tanggalnya.');
        expect(scheduler.errorOf('scheduled_time')).toContain('09:30');

        scheduler.form.scheduled_on = '2026-12-16';
        scheduler.form.scheduled_time = '09.30';
        scheduler.save();
        expect(sent[0]).toMatchObject({
            verb: 'post',
            url: '/performance/one-on-ones',
            data: { tenant: 't', with_employee_id: 1, scheduled_on: '2026-12-16' },
        });
        expect(sent[0].data.client_key).toBeTruthy();
    });

    it('sends the notes with the version they were written on, and marks the meeting', () => {
        const content = useMeetingContent('t', () => meeting);
        content.form.shared_notes = 'Sepakat';
        content.save();
        useMeetingStatus('t', 7).mark('held');

        expect(sent).toMatchObject([
            { verb: 'put', url: '/performance/one-on-ones/7', data: { revision: 3, shared_notes: 'Sepakat' } },
            { verb: 'put', url: '/performance/one-on-ones/7/status', data: { tenant: 't', status: 'held' } },
        ]);
    });

    it('adds, rewrites and ticks off an action item', () => {
        const items = useActionItems('t', 7);
        items.save();
        expect(sent).toEqual([]);
        expect(items.errorOf('action_text')).toContain('dikerjakan');

        items.form.action_text = 'Siapkan laporan';
        items.form.owner_employee_id = '1';
        items.form.due_on = '2026-12-20';
        items.save();
        items.edit(item);
        items.save();
        items.mark(5, 'done');

        expect(sent).toMatchObject([
            { verb: 'post', url: '/performance/one-on-ones/7/action-items', data: { owner_employee_id: 1 } },
            { verb: 'put', url: '/performance/action-items/5', data: { action_text: 'Siapkan laporan' } },
            { verb: 'put', url: '/performance/action-items/5/status', data: { status: 'done' } },
        ]);
    });

    it('sends feedback in the class chosen, and removes only after asking', () => {
        const writer = useFeedbackForm('t', 'recipient');
        writer.ask();
        writer.send();
        expect(sent).toEqual([]);

        writer.form.recipient_id = 1;
        writer.form.feedback_text = 'Bagus';
        writer.send();
        const removal = useRemoval('t');
        removal.remove();
        removal.removing.value = 3;
        removal.remove();

        expect(sent).toMatchObject([
            { verb: 'post', url: '/performance/feedback', data: { recipient_id: 1, visibility: 'recipient' } },
            { verb: 'delete', url: '/performance/feedback/3', data: { tenant: 't' } },
        ]);
    });

    it('knows what is missing', () => {
        expect(validTime('')).toBe(true);
        expect(validTime('09.30')).toBe(true);
        expect(validTime('9:30')).toBe(false);
        expect(meetingDay('2026-12-16', '09:30')).toContain('09:30');
        expect(
            meetingProblems({ with_employee_id: '', scheduled_on: '', scheduled_time: '', agenda: '' }),
        ).toHaveProperty('with_employee_id');
        expect(actionProblems({ owner_employee_id: '', action_text: ' ', due_on: '' })).toHaveProperty('due_on');
        expect(feedbackProblems({ recipient_id: null, visibility: 'company', feedback_text: '' })).toHaveProperty(
            'recipient_id',
        );
    });
});
