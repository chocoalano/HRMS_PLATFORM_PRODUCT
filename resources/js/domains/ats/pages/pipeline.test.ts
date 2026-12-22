/** What the pipeline pages and their rules say, in each state a person can find them in. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import {
    cannotScore,
    columns,
    daysInStage,
    historySentence,
    interviewProblems,
    minutesOf,
    openingsFor,
    pipelineNotice,
    reordered,
    targets,
} from '../schemas/pipeline';
import type {
    ApplicationAllowed,
    Card,
    HistoryEntry,
    Interview,
    PipelineAllowed,
    PipelineRequisition,
    Stage,
} from '../types/pipeline';
import ApplicationPage from './ats/Application.vue';
import MyInterviewsPage from './ats/MyInterviews.vue';
import PipelinePage from './ats/Pipeline.vue';
import TalentPoolPage from './ats/TalentPool.vue';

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
        useForm: (fields: object) =>
            reactive({
                ...fields,
                errors: {},
                processing: false,
                clearErrors: vi.fn(),
                setError: vi.fn(),
                post: vi.fn(),
                put: vi.fn(),
                delete: vi.fn(),
            }),
    };
});

async function show(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/\s+/g, ' ');
}

const stages: Stage[] = [
    { id: 1, name: 'Applied', kind: 'active' },
    { id: 2, name: 'Screening', kind: 'active' },
    { id: 3, name: 'Offering', kind: 'active' },
    { id: 4, name: 'Hired', kind: 'hired' },
    { id: 5, name: 'Rejected', kind: 'rejected' },
];

const card = (over: Partial<Card> = {}): Card => ({
    id: 11,
    candidate_id: 7,
    name: 'Siti Aminah',
    stage_id: 1,
    status: 'active',
    version: 1,
    days: 0,
    consent_covers: true,
    removed: false,
    ...over,
});

const requisition: PipelineRequisition = {
    id: 3,
    number: 'REQ-2026-0003',
    title: 'Tambahan kasir',
    position_title: 'Kasir',
    headcount: 2,
    status: 'open',
};

const all: PipelineAllowed = { add: true, forward: true, end: true, stages: true };

describe('the rules of the board', () => {
    it('puts each card on its stage and keeps those who withdrew apart', () => {
        const cards = [card(), card({ id: 12, stage_id: 2 }), card({ id: 13, status: 'withdrawn' })];

        const found = columns(stages, cards).map((column) => column.cards.map((one) => one.id));

        expect(found).toEqual([[11], [12], [], [], []]);
    });

    it('offers only the stages a card may be sent to', () => {
        const names = (one: Card, allowed: { forward: boolean; end: boolean }) =>
            targets(stages, one, allowed).map((stage) => stage.name);

        expect(names(card(), all)).toEqual(['Screening', 'Offering', 'Hired', 'Rejected']);
        // A closed requisition only lets what is left be ended.
        expect(names(card(), { forward: false, end: true })).toEqual(['Rejected']);
        expect(names(card(), { forward: false, end: false })).toEqual([]);
        // Someone who withdrew may be taken up again, also on the stage they left, but not rejected.
        expect(names(card({ status: 'withdrawn' }), all)).toEqual(['Applied', 'Screening', 'Offering', 'Hired']);
        expect(names(card({ status: 'rejected', stage_id: 5 }), all)).not.toContain('Rejected');
    });

    it('moves a stage one step among those that may be reordered', () => {
        expect(reordered(stages, 2, -1)).toEqual([2, 1, 3]);
        expect(reordered(stages, 2, 1)).toEqual([1, 3, 2]);
        expect(reordered(stages, 1, -1)).toBeNull();
        expect(reordered(stages, 3, 1)).toBeNull();
        expect(reordered(stages, 4, -1)).toBeNull();
    });

    it('says why a requisition takes less than usual', () => {
        expect(pipelineNotice('open', 3)).toBeNull();
        expect(pipelineNotice('on_hold', 0)).toContain('ditahan');
        expect(pipelineNotice('closed', 2)).toContain('Tolak atau catat mundur');
        expect(pipelineNotice('closed', 0)).toBe('Lowongan sudah ditutup.');
        expect(pipelineNotice('filled', 1)).toContain('terpenuhi');
    });

    it('offers only openings the candidate is not already running for', () => {
        const openings = [1, 2].map((id) => ({ id, number: `R-${id}`, title: 'T', position_title: 'P' }));
        const applied = (status: 'active' | 'rejected') => [
            { id: 9, requisition_id: 1, number: 'R-1', title: 'T', position_title: 'P', stage: 'Applied', status },
        ];

        expect(openingsFor(openings, applied('active')).map((one) => one.id)).toEqual([2]);
        expect(openingsFor(openings, applied('rejected')).map((one) => one.id)).toEqual([1, 2]);
    });

    it('tells history and time in the stage in words', () => {
        const entry = (over: Partial<HistoryEntry>): HistoryEntry => ({
            id: 1,
            event: 'moved',
            from: 'Screening',
            to: 'Offering',
            at: '',
            by: null,
            reason: null,
            ...over,
        });

        expect(historySentence(entry({}))).toBe('Screening ke Offering');
        expect(historySentence(entry({ event: 'added', from: null, to: 'Applied' }))).toBe(
            'Dimasukkan ke tahap Applied',
        );
        expect(historySentence(entry({ event: 'withdrawn' }))).toContain('Mundur');
        expect(daysInStage(0)).toBe('Masuk tahap ini hari ini');
        expect(daysInStage(4)).toBe('4 hari di tahap ini');
    });
});

describe('the interview form', () => {
    const draft = {
        date: '2026-12-16',
        starts: '09:00',
        ends: '10:00',
        place: 'Ruang rapat',
        note: '',
        criteria: [{ name: 'Teknis', weight: 60 }],
        interviewers: [1],
    };

    it('reads a time of day', () => {
        expect(minutesOf('9.05')).toBe(545);
        for (const bad of ['', '24:00', '09:60', '0900', 'pagi']) expect(minutesOf(bad)).toBeNull();
    });

    it('says what is missing before it is sent', () => {
        expect(interviewProblems(draft)).toEqual({});
        expect(
            Object.keys(
                interviewProblems({ ...draft, date: '', ends: '08:00', place: ' ', criteria: [], interviewers: [] }),
            ).sort(),
        ).toEqual(['criteria', 'date', 'ends', 'interviewers', 'place']);
        const twice = [
            { name: 'Teknis', weight: 1 },
            { name: 'teknis', weight: 1 },
        ];
        expect(interviewProblems({ ...draft, criteria: twice }).criteria).toBeDefined();
    });

    it('names the chosen interviewers who cannot score yet', () => {
        const panel = [
            { id: 1, name: 'Dewi', number: 'E-1', can_score: true },
            { id: 2, name: 'Eko', number: 'E-2', can_score: false },
        ];

        expect(cannotScore(panel, [1, 2])).toEqual(['Eko']);
        expect(cannotScore(panel, [1])).toEqual([]);
    });
});

describe('the pipeline board', () => {
    const props = { tenant: 't1', requisition, stages, cards: [card()], choices: [], can: all };

    it('draws a column for every stage with its cards and the menu that moves them', async () => {
        const html = await renderToString(createSSRApp({ render: () => h(PipelinePage, props) }));

        for (const stage of stages) expect(html).toContain(stage.name);
        expect(html).toContain('Siti Aminah');
        expect(html).toContain('aria-label="Tindakan untuk Siti Aminah"');
        expect(html).toContain('Masukkan kandidat');
        expect(html).toContain('Atur tahap');
    });

    it('leaves no menu on an application whose candidate data is gone', async () => {
        const html = await renderToString(
            createSSRApp({
                render: () => h(PipelinePage, { ...props, cards: [card({ name: 'Data dihapus', removed: true })] }),
            }),
        );

        expect(html).toContain('Data dihapus');
        expect(html).not.toContain('aria-label="Tindakan untuk');
        expect(html).not.toContain('/ats/applications/');
    });

    it('says a held requisition takes nothing and offers no way to add', async () => {
        const text = await show(PipelinePage, {
            ...props,
            requisition: { ...requisition, status: 'on_hold' },
            can: { add: false, forward: false, end: false, stages: true },
        });

        expect(text).toContain('Lowongan ditahan');
        expect(text).not.toContain('Masukkan kandidat');
    });

    it('says when nobody has been taken in, and when there is no pipeline', async () => {
        expect(await show(PipelinePage, { ...props, cards: [] })).toContain('Belum ada kandidat di lowongan ini');
        expect(await show(PipelinePage, { ...props, stages: [], cards: [] })).toContain('Pipeline belum dibuka');
    });

    it('flags a consent that ran out and lists those who withdrew apart', async () => {
        const text = await show(PipelinePage, {
            ...props,
            cards: [card({ consent_covers: false }), card({ id: 12, name: 'Bayu', status: 'withdrawn', stage_id: 2 })],
        });

        expect(text).toContain('Persetujuan habis');
        expect(text).toContain('Mundur (1)');
        expect(text).toContain('dari tahap Screening');
    });
});

describe('one application', () => {
    const interview = (over: Partial<Interview> = {}): Interview => ({
        id: 5,
        starts_at: '16-12-2026 09:00 WIB',
        ends: '10:00',
        place: 'Ruang rapat',
        note: '',
        criteria: [{ name: 'Teknis', weight: 100 }],
        interviewers: [{ id: 3, name: 'Dewi Lestari', scored: null }],
        cancelled: false,
        mine: true,
        can_score: true,
        can_cancel: false,
        can_move: false,
        date: '2026-12-16',
        starts: '09:00',
        ...over,
    });
    const evaluator: ApplicationAllowed = { recruit: false, forward: false, end: false, schedule: false };
    const props = {
        tenant: 't1',
        application: { id: 11, status: 'active' as const, stage_id: 2, stage: 'Screening', version: 2 },
        candidate: { id: null, name: 'Siti Aminah', consent_covers: true, shared_cv: false },
        requisition,
        stages,
        history: [
            { id: 1, event: 'added' as const, from: null, to: 'Applied', at: '14-12-2026', by: null, reason: null },
        ],
        interviews: [interview()],
        scorecards: [],
        hidden_scores: 1,
        panel: [],
        can: evaluator,
        offers: null,
        offering: null,
    };

    it('gives an interviewer no way to the candidate and keeps the others’ scores back', async () => {
        const html = await renderToString(createSSRApp({ render: () => h(ApplicationPage, props) }));

        expect(html).not.toContain('/ats/candidates/');
        expect(html).toContain('/ats/my-interviews');
        expect(html).toContain('1 penilaian lain tampil setelah Anda mengirim');
        expect(html).toContain('Isi penilaian');
        expect(html).toContain('/ats/interviews/5/calendar');
        expect(html).not.toContain('Jadwalkan wawancara');
        expect(html).not.toContain('Batalkan wawancara');
    });

    it('gives a recruiter the candidate, the moves and the scores', async () => {
        const text = await show(ApplicationPage, {
            ...props,
            candidate: { id: 7, name: 'Siti Aminah', consent_covers: true, shared_cv: false },
            can: { recruit: true, forward: true, end: true, schedule: true },
            hidden_scores: 0,
            scorecards: [
                {
                    id: 1,
                    interview_id: 5,
                    evaluator: 'Eko Saputra',
                    scores: [{ name: 'Teknis', weight: 100, score: 4 }],
                    total: 80,
                    note: 'Sangat baik',
                    submitted_at: '16-12-2026',
                    mine: false,
                },
            ],
        });

        expect(text).toContain('Data kandidat');
        expect(text).toContain('Pindahkan');
        expect(text).toContain('Jadwalkan wawancara');
        expect(text).toContain('80 dari 100');
        expect(text).toContain('Teknis 4/5');
    });

    it('offers to move an interview and to read the CV without contacts', async () => {
        const html = await renderToString(
            createSSRApp({
                render: () =>
                    h(ApplicationPage, {
                        ...props,
                        candidate: { id: null, name: 'Siti Aminah', consent_covers: true, shared_cv: true },
                        interviews: [interview({ can_move: true })],
                    }),
            }),
        );

        expect(html).toContain('Ubah jadwal');
        expect(html).toContain('/ats/applications/11/shared-cv');
    });

    it('tells an interviewer without the permission why they cannot score', async () => {
        const text = await show(ApplicationPage, {
            ...props,
            interviews: [
                interview({ can_score: false, interviewers: [{ id: 3, name: 'Dewi Lestari', scored: false }] }),
            ],
        });

        expect(text).toContain('belum punya izin menilai');
    });
});

describe('my interviews', () => {
    const one = {
        id: 5,
        application_id: 11,
        candidate: 'Siti Aminah',
        position_title: 'Kasir',
        requisition_title: 'Tambahan kasir',
        starts_at: '16-12-2026 09:00 WIB',
        ends: '10:00',
        place: 'Ruang rapat',
        scored: false,
    };

    it('lists what waits to be scored', async () => {
        const text = await show(MyInterviewsPage, { tenant: 't1', interviews: [one], linked: true });

        expect(text).toContain('Siti Aminah');
        expect(text).toContain('Belum dinilai');
        expect(text).toContain('1 menunggu penilaian Anda');
    });

    it('says when there is none, and when the account has no employee record', async () => {
        expect(await show(MyInterviewsPage, { tenant: 't1', interviews: [], linked: true })).toContain(
            'Belum ada wawancara',
        );
        expect(await show(MyInterviewsPage, { tenant: 't1', interviews: [], linked: false })).toContain(
            'Akun belum terhubung',
        );
    });
});

describe('the talent pool', () => {
    const row = {
        id: 7,
        full_name: 'Siti Aminah',
        source: 'job_board',
        status: 'rejected',
        talent_pool: true,
        has_cv: false,
        consent_until: '2027-12-14',
        consent_covers: true,
        applications: [],
    };
    const paged = (data: unknown[]) => ({
        data,
        total: data.length,
        from: 1,
        to: data.length,
        current_page: 1,
        last_page: 1,
    });

    it('invites the first one when empty', async () => {
        const text = await show(TalentPoolPage, { tenant: 't1', candidates: paged([]), openings: [] });

        expect(text).toContain('Talent pool masih kosong');
    });

    it('offers to put someone forward only while their consent holds', async () => {
        const with_ = await show(TalentPoolPage, { tenant: 't1', candidates: paged([row]), openings: [] });
        const without = await show(TalentPoolPage, {
            tenant: 't1',
            candidates: paged([{ ...row, consent_covers: false }]),
            openings: [],
        });

        expect(with_).toContain('Lamarkan');
        expect(without).toContain('Catat persetujuan baru sebelum melamarkan.');
    });
});
