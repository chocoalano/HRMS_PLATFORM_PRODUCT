/** What an offer's card and its rules say, and what its buttons send. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { subjectLabels } from '@/domains/approvals/schemas/labels';
import { accessActionLabels, placeholderLabels } from '@/domains/employees/schemas/labels';
import { useOfferActions, useOfferForm } from '../composables/useOffers';
import {
    makesVersion,
    offerDraftOf,
    offerPayload,
    offerProblems,
    offerStatusLabels,
    offerStatusVariant,
    salaryHint,
    seatsNotice,
} from '../schemas/offer';
import type { Offer, OfferPanel } from '../types/offer';
import ApplicationPage from './ats/Application.vue';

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
        router: { get: vi.fn() },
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
            const submit = (verb: string) => (url: string) => {
                const data = Object.fromEntries(Object.keys(fields).map((key) => [key, form[key]]));
                sent.push({ verb, url, data: shape(data) });
            };
            form.post = submit('post');
            form.put = submit('put');

            return form;
        },
    };
});

async function text(props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(ApplicationPage as Component, props) }));

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/\s+/g, ' ');
}

const offer = (over: Partial<Offer> = {}): Offer => ({
    id: 21,
    version: 1,
    status: 'draft',
    job_title: 'Kasir',
    salary: 6_000_000,
    start_date: '2027-01-04',
    expires_on: '2026-12-23',
    template_id: 4,
    above_budget: false,
    letter: 'Kepada Siti Aminah',
    letter_problem: null,
    response_reason: null,
    sent_at: null,
    answered_at: null,
    approval: null,
    can: { send: false, submit: false, revise: false, withdraw: false, respond: false, download: false },
    ...over,
});

const panel = (over: Partial<OfferPanel> = {}): OfferPanel => ({
    salary_min: 5_000_000,
    salary_max: 7_000_000,
    today: '2026-12-16',
    templates: [{ id: 4, name: 'Surat penawaran' }],
    blocked: null,
    can_create: true,
    seats: { headcount: 2, taken: 0, offered: 0 },
    ...over,
});

const page = (offers: Offer[] | null, offering: OfferPanel | null) => ({
    tenant: 't1',
    application: { id: 11, status: 'active', stage_id: 2, stage: 'Screening', version: 2 },
    candidate: { id: 7, name: 'Siti Aminah', consent_covers: true },
    requisition: {
        id: 3,
        number: 'REQ-2026-0003',
        title: 'Tambahan kasir',
        position_title: 'Kasir',
        headcount: 2,
        status: 'open',
    },
    stages: [],
    history: [],
    interviews: [],
    scorecards: [],
    hidden_scores: 0,
    panel: [],
    can: { recruit: true, forward: true, end: true, schedule: false },
    offers,
    offering,
});

beforeEach(() => sent.splice(0));

describe('the offers of an application', () => {
    it('shows nothing about offers or pay to whoever was given none', async () => {
        const shown = await text(page(null, null));

        expect(shown).not.toContain('Offer');
        expect(shown).not.toContain('Gaji');
    });

    it('invites the first offer', async () => {
        const shown = await text(page([], panel()));

        expect(shown).toContain('Belum ada offer');
        expect(shown).toContain('dan HR. Buat offer');
        expect(shown).toContain('setelah kandidat siap ditawari');
    });

    it('lets a sent offer be answered and its letter downloaded', async () => {
        const one = offer({
            status: 'sent',
            sent_at: '16-12-2026 09:00 WIB',
            can: { send: false, submit: false, revise: true, withdraw: true, respond: true, download: true },
        });
        const html = await renderToString(
            createSSRApp({ render: () => h(ApplicationPage as Component, page([one], panel())) }),
        );

        expect(html).toContain('/ats/offers/21/letter');
        for (const words of [
            'Menunggu jawaban',
            'Catat diterima',
            'Catat ditolak',
            'Tidak ada jawaban',
            'Dikirim 16-12-2026',
        ]) {
            expect(html).toContain(words);
        }
        expect(html).not.toContain('Kirim offer');
    });

    it('asks for approval above the maximum instead of sending', async () => {
        const one = offer({
            salary: 8_000_000,
            above_budget: true,
            can: { send: false, submit: true, revise: true, withdraw: true, respond: false, download: false },
        });
        const shown = await text(page([one], panel()));

        expect(shown).toContain('Di atas maksimum');
        expect(shown).toContain('Ajukan persetujuan');
        expect(shown).not.toContain('Kirim offer');
    });

    it('says why nothing can be offered and when the seats are gone', async () => {
        const shown = await text(
            page(
                [],
                panel({
                    blocked: 'Lowongan sudah ditutup.',
                    can_create: false,
                    seats: { headcount: 1, taken: 1, offered: 1 },
                }),
            ),
        );

        expect(shown).toContain('Lowongan sudah ditutup.');
        expect(shown).not.toContain('dan HR. Buat offer');
        expect(shown).toContain('Belum ada tawaran untuk lamaran ini.');
        expect(seatsNotice({ headcount: 1, taken: 1, offered: 1 })?.tone).toBe('danger');
        expect(seatsNotice({ headcount: 2, taken: 1, offered: 2 })?.tone).toBe('warning');
        expect(seatsNotice({ headcount: 2, taken: 0, offered: 1 })).toBeNull();
    });
});

describe('the rules of an offer', () => {
    it('names every status', () => {
        expect(Object.keys(offerStatusLabels)).toHaveLength(9);
        expect(offerStatusVariant('declined')).toBe('destructive');
        expect(offerStatusVariant('accepted')).toBe('default');
        expect(offerStatusVariant('draft')).toBe('outline');
    });

    it('makes a new version of anything that already left draft', () => {
        const approval = offer().approval;
        expect(makesVersion({ status: 'draft', approval })).toBe(false);
        expect(makesVersion({ status: 'draft', approval: { state: 'rejected' } as Offer['approval'] })).toBe(true);
        expect(makesVersion({ status: 'sent', approval })).toBe(true);
    });

    it('starts from the position and a week to answer, or from the version changed', () => {
        expect(offerDraftOf(panel(), 'Kasir')).toEqual({
            template_id: '4',
            job_title: 'Kasir',
            salary: '',
            start_date: '',
            expires_on: '2026-12-23',
        });
        expect(offerDraftOf(panel(), 'Kasir', offer({ job_title: 'Kasir senior' })).job_title).toBe('Kasir senior');
    });

    it('warns of pay above the maximum while it is typed', () => {
        expect(salaryHint('6.000.000', 5_000_000, 7_000_000)).not.toContain('perlu persetujuan');
        expect(salaryHint('8000000', 5_000_000, 7_000_000)).toContain('perlu persetujuan');
        expect(salaryHint('', 5_000_000, 7_000_000)).toContain('Rentang permintaan');
    });

    it('finds what needs no server to see and sends pay without dots', () => {
        const empty = { template_id: '', job_title: ' ', salary: 'enam', start_date: '', expires_on: '2026-12-01' };
        expect(Object.keys(offerProblems(empty, '2026-12-16'))).toEqual([
            'template_id',
            'job_title',
            'salary',
            'start_date',
            'expires_on',
        ]);
        expect(offerPayload({ ...empty, salary: '6.000.000' }).salary).toBe('6000000');
    });

    it('has words for its approval, its letter fields and its download', () => {
        expect(subjectLabels.offer).toBe('Offer di atas anggaran');
        expect(placeholderLabels.salary).toBe('gaji');
        expect(placeholderLabels.offer_expires_on).toBe('batas jawaban offer');
        expect(accessActionLabels['ats.offer_downloaded']).toBe('Mengunduh surat penawaran');
    });
});

describe('what the buttons send', () => {
    it('saves a new offer to the application and a change to the version', () => {
        const writing = useOfferForm(
            't1',
            () => 11,
            () => panel(),
        );
        writing.start('Kasir');
        const done = vi.fn();
        writing.save(done);
        expect(sent).toHaveLength(0);
        expect(writing.errorOf('salary')).toContain('Isi gaji');

        writing.start('Kasir', offer({ status: 'sent' }));
        writing.save(done);
        expect(sent[0]).toMatchObject({
            verb: 'put',
            url: '/ats/offers/21',
            data: { tenant: 't1', salary: '6000000', template_id: '4' },
        });
    });

    it('wants a reason for a no and sends only what the answer carries', () => {
        const actions = useOfferActions('t1');

        actions.ask('declined', offer({ status: 'sent' }));
        actions.confirm();
        expect(sent).toHaveLength(0);
        expect(actions.reasonError.value).toBe('Tulis alasannya.');

        actions.ask('accepted', offer({ status: 'sent' }));
        actions.confirm();
        expect(sent[0]).toEqual({
            verb: 'post',
            url: '/ats/offers/21/response',
            data: { tenant: 't1', outcome: 'accepted' },
        });

        actions.ask('send', offer());
        actions.confirm();
        expect(sent[1]).toEqual({ verb: 'post', url: '/ats/offers/21/dispatch', data: { tenant: 't1' } });

        actions.ask('withdraw', offer());
        actions.confirm();
        expect(sent[2]).toEqual({
            verb: 'post',
            url: '/ats/offers/21/withdrawal',
            data: { tenant: 't1', reason: '' },
        });
    });
});
