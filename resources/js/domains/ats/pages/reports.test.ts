/** What the reports, the retention settings and their forms say and send. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { useChannelPosts, useCostForm, useDataRequests, useRetentionForm } from '../composables/useReports';
import { keepingSentence, requestState } from '../schemas/report';
import type { Report, RetentionSettings } from '../types/report';
import ReportsPage from './ats/Reports.vue';
import RetentionPage from './ats/Retention.vue';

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
            form.delete = submit('delete');

            return form;
        },
    };
});

beforeEach(() => {
    sent.length = 0;
});

async function show(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return { html, text: html.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/[\s ]+/g, ' ') };
}

const funnel = {
    applications: 4,
    stages: [{ name: 'Screening', reached: 4, rejected: 1, withdrawn: 1, drop_off: 50 }],
};

const report: Report = {
    time_to_hire: {
        lines: [
            {
                requisition_id: 1,
                number: 'REQ-2026-0001',
                title: 'Tambahan kasir',
                hires: 1,
                days_from_opening: 12,
                days_from_application: null,
            },
        ],
        hires: 1,
        days_from_opening: 12,
        days_from_application: null,
    },
    sources: [{ source: 'agency', applications: 4, hired: 0, conversion: 0, cost: 750_000, cost_per_hire: null }],
    stage_ages: [],
    opening_ages: [],
    offers: {
        sent: 0,
        accepted: 0,
        declined: 0,
        expired: 0,
        no_response: 0,
        withdrawn: 0,
        waiting: 0,
        acceptance: 0,
    },
    late_tasks: [],
    first_day: { hires: 0, ready: 0, items: [] },
};

const reports = {
    tenant: 't1',
    from: '2025-12-17',
    to: '2026-12-17',
    today: '2026-12-17',
    funnel,
    report,
    costs: [{ id: 2, source: 'agency', amount: 750_000, spent_on: '2026-12-01', note: 'Komisi' }],
};

describe('the recruitment reports', () => {
    it('shows every table to whoever keeps recruitment, each with its download', async () => {
        const { html, text } = await show(ReportsPage, reports);

        for (const title of ['Waktu merekrut', 'Sumber kandidat', 'Umur pipeline', 'Kesiapan hari pertama']) {
            expect(text).toContain(title);
        }
        expect(text).toContain('12 hari');
        expect(text).toContain('Rp 750.000');
        expect(text).toContain('Penerimaan offer -');
        expect(text).toContain('Belum ada offer yang dikirim');
        for (const section of ['funnel', 'time-to-hire', 'sources', 'ageing', 'offers', 'onboarding']) {
            expect(html).toContain(`/ats/report-files/${section}?from=2025-12-17&amp;to=2026-12-17`);
        }
    });

    it('gives a recruiter the funnel and the costs only', async () => {
        const { html, text } = await show(ReportsPage, { ...reports, report: null });

        expect(text).toContain('Corong dan drop-off');
        expect(text).toContain('50%');
        expect(text).toContain('Biaya per sumber');
        expect(text).not.toContain('Waktu merekrut');
        expect(text).not.toContain('Penerimaan offer');
        expect(html).not.toContain('/ats/report-files/sources');
    });
});

describe('the retention settings', () => {
    const props = {
        tenant: 't1',
        settings: { months: 12, mode: 'anonymize' },
        max_months: 12,
        waiting: [{ candidate_id: 7, name: 'Siti Aminah', kind: 'erasure', received_on: '2026-12-16' }],
        can: { open_candidates: true },
    };

    it('says what waits, and links to the candidate only for who may open them', async () => {
        const recruiter = await show(RetentionPage, props);
        expect(recruiter.text).toContain('Siti Aminah');
        expect(recruiter.html).toContain('/ats/candidates/7');

        const keeper = await show(RetentionPage, {
            ...props,
            waiting: [{ ...props.waiting[0], name: '' }],
            can: { open_candidates: false },
        });
        expect(keeper.text).toContain('Kandidat #7');
        expect(keeper.html).not.toContain('/ats/candidates/7');
    });

    it('asks once more before anything that removes data sooner or for good', () => {
        const found: RetentionSettings = { months: 6, mode: 'anonymize' };
        const form = useRetentionForm('t1', 12, () => found);

        form.form.months = '13';
        form.review();
        expect(form.errorOf('months')).toBe('Masa simpan 1 sampai 12 bulan.');

        form.form.months = '3';
        form.review();
        expect(form.confirming.value).toBe(true);
        expect(sent).toEqual([]);

        form.confirming.value = false;
        form.form.months = '6';
        form.form.mode = 'delete';
        form.review();
        expect(form.confirming.value).toBe(true);
        expect(sent).toEqual([]);

        form.save();
        expect(sent).toEqual([
            { verb: 'put', url: '/ats/retention-settings', data: { tenant: 't1', months: 6, mode: 'delete' } },
        ]);
    });

    it('saves a longer time at once', () => {
        const form = useRetentionForm('t1', 12, () => ({ months: 6, mode: 'anonymize' }));

        form.form.months = '9';
        form.review();

        expect(form.confirming.value).toBe(false);
        expect(sent).toHaveLength(1);
    });
});

describe('what the forms send', () => {
    it('sends a cost as a whole number of rupiah', () => {
        const cost = useCostForm('t1', '2026-12-17');

        cost.save();
        expect(cost.errorOf('source')).toBe('Pilih sumbernya.');
        expect(sent).toEqual([]);

        Object.assign(cost.form, { source: 'agency', amount: '1.500.000' });
        cost.save();
        expect(sent[0]?.url).toBe('/ats/source-costs');
        expect(sent[0]?.data).toMatchObject({ tenant: 't1', source: 'agency', amount: 1_500_000 });

        cost.remove(2);
        expect(sent[1]).toMatchObject({ verb: 'delete', url: '/ats/source-costs/2' });
    });

    it('wants a web address for a publication link', () => {
        const posts = useChannelPosts('t1', '2026-12-17', () => 3);

        Object.assign(posts.form, { channel: 'Bursa kerja', link: 'javascript:alert(1)' });
        posts.save(vi.fn());
        expect(posts.errorOf('link')).toContain('http://');
        expect(sent).toEqual([]);

        posts.form.link = 'https://contoh.com/kasir';
        posts.save(vi.fn());
        posts.endRemaining();
        expect(sent.map((one) => one.url)).toEqual([
            '/ats/requisitions/3/channel-posts',
            '/ats/requisitions/3/closures',
        ]);
    });

    it('records what a candidate asked, not in the future', () => {
        const request = useDataRequests('t1', '2026-12-17', () => 7);

        Object.assign(request.form, { kind: 'erasure', method: 'email', received_on: '2026-12-18' });
        request.save(vi.fn());
        expect(request.errorOf('received_on')).toBe('Tanggalnya tidak boleh di masa depan.');
        expect(sent).toEqual([]);

        request.form.received_on = '2026-12-17';
        request.save(vi.fn());
        request.cancel(4, vi.fn());
        expect(sent.map((one) => [one.verb, one.url])).toEqual([
            ['post', '/ats/candidates/7/data-requests'],
            ['delete', '/ats/candidates/7/data-requests/4'],
        ]);
    });
});

describe('what a candidate page says of keeping data', () => {
    it('tells until when, and what a hire keeps', () => {
        expect(keepingSentence({ requests: [], kept_until: '2027-12-17' }, true)).toBe(
            'CV, bukti persetujuan, dan catatan disimpan sampai 17 Desember 2027.',
        );
        expect(keepingSentence({ requests: [], kept_until: null }, false)).toContain('tidak ada lamaran');
        expect(
            requestState({
                id: 1,
                kind: 'withdrawal',
                method: 'email',
                received_on: '2026-12-10',
                recorded_by: 'Rina',
                state: 'fulfilled',
                ended_on: '2026-12-11',
            }),
        ).toBe('Dijalankan 11 Desember 2026');
    });
});
