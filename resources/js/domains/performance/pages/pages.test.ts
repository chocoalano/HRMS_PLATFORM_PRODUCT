/** What the performance pages show, and what their forms send. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, nextTick, reactive, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { useCompetencies } from '../composables/useCompetencies';
import { useCycleActions, useCycleForm } from '../composables/useCycles';
import { useCheckin, useGoalEditor, usePlanActions } from '../composables/useGoals';
import { useAcknowledgement, useCalibrationForm, useCommittee, usePotential } from '../composables/useResults';
import { usePeers, useReviewForm } from '../composables/useReviews';
import {
    bar,
    boxName,
    calibrationDraft,
    cycleDraft,
    cycleProblems,
    goalDraft,
    goalPayload,
    goalProblems,
    measureSentence,
    nextStep,
    number,
    reviewDraft,
} from '../schemas/performance';
import type { Cycle, CycleSettings, Goal, Member, Plan, ScoreRow } from '../types/performance';
import CalibrationPage from './performance/Calibration.vue';
import CompetenciesPage from './performance/Competencies.vue';
import CyclePage from './performance/Cycle.vue';
import CyclesPage from './performance/Cycles.vue';
import MyGoalsPage from './performance/MyGoals.vue';
import MyResultPage from './performance/MyResult.vue';
import MyReviewsPage from './performance/MyReviews.vue';
import NineBoxPage from './performance/NineBox.vue';
import PeerProposalsPage from './performance/PeerProposals.vue';
import ReportsPage from './performance/Reports.vue';
import ResultsPage from './performance/Results.vue';
import ReviewFormPage from './performance/ReviewForm.vue';
import TeamGoalsPage from './performance/TeamGoals.vue';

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
            post: (url: string, data: Record<string, unknown>) => sent.push({ verb: 'post', url, data }),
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

// A closed dialog draws nothing here: where a test asks, what it would say is drawn in place.
const dialogs = vi.hoisted(() => ({ drawn: false }));

vi.mock('@/shared/components/feedback/ConfirmDialog.vue', async () => {
    const { defineComponent, h: draw } = await import('vue');

    return {
        default: defineComponent({
            props: { title: { type: String, default: '' }, description: { type: String, default: '' } },
            setup: (props) => () => (dialogs.drawn ? draw('p', `[${props.title}] ${props.description}`) : null),
        }),
    };
});

async function text(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/\s+/g, ' ');
}

const settings: CycleSettings = {
    kpi_weight: 70,
    competency_weight: 30,
    scale_labels: ['A', 'B', 'C', 'D', 'E'],
    relation_weights: { manager: 50, self_assessment: 10, peer: 25, subordinate: 15 },
    anonymity_threshold: 3,
    achievement_cap: 120,
};

const cycle: Cycle = {
    id: 4,
    name: 'Semester 1 2027',
    starts_on: '2027-01-01',
    ends_on: '2027-06-30',
    join_until: '2026-12-31',
    scope_kind: 'all',
    scope_names: [],
    cadence: 'biweekly',
    status: 'in_progress',
    settings,
};

const goal: Goal = {
    id: 9,
    level: 'individual',
    department: null,
    parent_id: 2,
    parent_title: 'Pendapatan',
    kind: 'kpi',
    title: 'Tiket selesai',
    description: '',
    weight: 100,
    achievement: '80',
    measures: [
        {
            id: 11,
            title: 'Tiket selesai',
            direction: 'maximize',
            target: '1500',
            unit: 'tiket',
            actual: '1200',
            actual_on: '2027-02-01',
            achievement: '80',
        },
    ],
    checkins: [
        {
            id: 7,
            checked_on: '2027-02-01',
            author: 'Budi Santoso',
            note: 'Sesuai rencana',
            values: [{ title: 'Tiket selesai', value: '1200', unit: 'tiket' }],
            evidence_name: 'laporan.pdf',
        },
    ],
};

const plan: Plan = {
    employee_id: 5,
    name: 'Budi Santoso',
    manager: 'Andi Pratama',
    status: 'approved',
    note: null,
    total_weight: 100,
    progress: '80',
    goals: [goal],
    reviews: [
        {
            action: 'approved',
            version: 1,
            note: null,
            actor: 'Andi Pratama',
            on: '2027-01-10T02:00:00Z',
            goals: [{ title: 'Tiket selesai', weight: 100, measures: [] }],
        },
    ],
    can_edit: true,
    can_decide: false,
    can_check_in: true,
};

const member: Member = {
    employee_id: 5,
    name: 'Budi Santoso',
    number: 'E-1',
    department: 'Operasional',
    position: 'Kasir',
    manager: 'Andi Pratama',
    has_left: false,
    plan_status: 'submitted',
    goals: 2,
    total_weight: 100,
    progress: '48',
};

const mine = { tenant: 't-1', has_record: true, cycles: [cycle], cycle, parents: [], shared: [] };

beforeEach(() => {
    sent.splice(0);
    dialogs.drawn = false;
});

describe('performance pages', () => {
    it('shows my goals with their weight, progress, history and evidence', async () => {
        const shown = await text(MyGoalsPage, { ...mine, plan });

        expect(shown).toContain('Target saya');
        expect(shown).toContain('Disetujui');
        expect(shown).toContain('Jumlah bobot 100%');
        expect(shown).toContain('Atasan: Andi Pratama');
        expect(shown).toContain('Mendukung: Pendapatan');
        expect(shown).toContain('target 1.500 tiket · tercatat 1.200 tiket');
        expect(shown).toContain('laporan.pdf');
        expect(shown).toContain('oleh Andi Pratama');
        expect(shown).toContain('Check-in');
    });

    it('says why there is nothing to do', async () => {
        const shown = await text(MyGoalsPage, {
            ...mine,
            has_record: false,
            cycles: [],
            cycle: null,
            plan: null,
        });

        expect(shown).toContain('belum terhubung ke data karyawan');
        expect(shown).toContain('Belum ada siklus untuk Anda');
    });

    it('offers to send only a draft set and to answer only what waits', async () => {
        const draft = await text(MyGoalsPage, { ...mine, plan: { ...plan, status: 'draft', can_check_in: false } });
        expect(draft).toContain('Kirim ke atasan');
        expect(draft).not.toContain('Setujui');

        const team = await text(TeamGoalsPage, {
            tenant: 't-1',
            has_record: true,
            cycles: [cycle],
            cycle,
            team: [member],
            plan: { ...plan, status: 'submitted', can_edit: false, can_decide: true, can_check_in: false },
            parents: [],
            potentials: [],
        });
        expect(team).toContain('1 menunggu Anda');
        expect(team).toContain('Target Budi Santoso');
        expect(team).toContain('Setujui');
        expect(team).toContain('Kembalikan');
        expect(team).not.toContain('Tambah target');
    });

    it('lists cycles, and one cycle with its people and shared goals', async () => {
        const list = await text(CyclesPage, {
            tenant: 't-1',
            cycles: [cycle],
            departments: [],
            branches: [],
            defaults: settings,
        });
        expect(list).toContain('Semester 1 2027');
        expect(list).toContain('Berjalan');

        const one = await text(CyclePage, {
            tenant: 't-1',
            cycle: { ...cycle, status: 'draft' },
            members: [member],
            goals: [{ ...goal, level: 'company', weight: 0, checkins: [] }],
            parents: [],
            eligible: [],
            competencies: [
                {
                    competency_id: 1,
                    target: 'department',
                    target_name: 'Operasional',
                    name: 'Kerja sama',
                    description: '',
                    levels: [],
                },
            ],
            library: [],
            departments: [],
            branches: [],
            positions: [],
            committee: [{ employee_id: 8, name: 'Fina Amalia', departments: ['Operasional'] }],
            candidates: [{ id: 6, name: 'Dewi Lestari', number: 'E-4' }],
        });
        expect(one).toContain('Komite kalibrasi');
        expect(one).toContain('Fina Amalia');
        expect(one).toContain('Simpan anggota');
        expect(one).toContain('Buka penyusunan target');
        expect(one).toContain('Hapus draf');
        expect(one).toContain('Peserta (1)');
        expect(one).toContain('Menunggu persetujuan');
        expect(one).toContain('Perusahaan');
        expect(one).toContain('Kerja sama');
    });

    it('shows the library with its rubric', async () => {
        const shown = await text(CompetenciesPage, {
            tenant: 't-1',
            competencies: [
                { id: 1, name: 'Kerja sama', description: '', levels: ['Jarang', 'b', 'c', 'd', 'e'], archived: true },
            ],
        });

        expect(shown).toContain('Jarang');
        expect(shown).toContain('Diarsipkan');
    });
});

describe('performance forms', () => {
    it('sends a new goal for the person it is written for, once it is complete', () => {
        const editor = useGoalEditor('t-1');
        editor.open({ cycle: 4, level: 'individual', employee: 5 });
        editor.save();
        expect(sent).toHaveLength(0);
        expect(editor.errorOf('title')).toBeTruthy();
        expect(editor.errorOf('weight')).toBeTruthy();

        editor.form.title = 'Tiket selesai';
        editor.form.weight = '60';
        editor.form.measures[0].target = '99,5';
        editor.save();

        expect(sent[0]).toMatchObject({
            verb: 'post',
            url: '/performance/goals',
            data: {
                tenant: 't-1',
                cycle_id: 4,
                level: 'individual',
                employee_id: 5,
                weight: 60,
                measures: [{ title: 'Tiket selesai', target: '99.5' }],
            },
        });
        expect(sent[0].data.client_key).toBeTruthy();
    });

    it('keeps the measures of a goal it rewrites', () => {
        const editor = useGoalEditor('t-1');
        editor.open({ cycle: 4, level: 'individual', employee: 5 }, goal);
        editor.save();

        expect(sent[0]).toMatchObject({ verb: 'put', url: '/performance/goals/9' });
        expect(sent[0].data.measures).toMatchObject([{ id: 11, target: '1500' }]);
    });

    it('sends a check-in with what was filled in only', () => {
        const checkin = useCheckin('t-1');
        checkin.ask(goal);
        checkin.save();
        expect(sent).toHaveLength(0);
        expect(checkin.valuesError.value).toContain('sekurangnya');

        checkin.form.values[0].value = 'banyak';
        checkin.save();
        expect(sent).toHaveLength(0);

        checkin.form.values[0].value = '1300';
        checkin.save();
        expect(sent[0]).toMatchObject({
            url: '/performance/goals/9/checkins',
            data: { values: [{ measure_id: 11, value: '1300' }] },
        });
        expect(sent[0].data).not.toHaveProperty('evidence');
    });

    it('reads a typed number the Indonesian way, so what the page shows comes back unchanged', () => {
        const draft = {
            ...goalDraft(null),
            title: 'Pendapatan',
            weight: '100',
            measures: [{ id: null, title: '', direction: 'maximize' as const, target: '', unit: '' }],
        };
        const sentTarget = (target: string) =>
            goalPayload({ ...draft, measures: [{ ...draft.measures[0], target }] }, 'individual').measures[0].target;

        expect(['1.500', '500.000', '1.500.000', '1.500,25', '1,5', '1.5', '0.500', '1500'].map(sentTarget)).toEqual([
            '1500',
            '500000',
            '1500000',
            '1500.25',
            '1.5',
            '1.5',
            '0.500',
            '1500',
        ]);
        for (const value of ['500000', '1500', '1500.25', '0.5', '1.125', '10000000000000.0001']) {
            expect(sentTarget(number(value))).toBe(value);
        }

        const checkin = useCheckin('t-1');
        checkin.ask(goal);
        checkin.form.values[0].value = '1.500';
        checkin.save();
        expect(sent[0]).toMatchObject({ data: { values: [{ measure_id: 11, value: '1500' }] } });
    });

    it('does not return a set without saying why', () => {
        const actions = usePlanActions('t-1');
        actions.askToReturn();
        actions.decide(4, 5, false);
        expect(sent).toHaveLength(0);
        expect(actions.noteError.value).toBeTruthy();

        actions.answer.note = 'Terlalu rendah';
        actions.decide(4, 5, false);
        actions.submit(4, 5);
        expect(sent[0]).toMatchObject({
            url: '/performance/cycles/4/plans/5',
            data: { approved: false, note: 'Terlalu rendah' },
        });
        expect(sent[1]).toMatchObject({ url: '/performance/cycles/4/submission', data: { employee_id: 5 } });
    });

    it('checks a cycle before it is sent, and moves it with the tenant it was opened for', () => {
        const editor = useCycleForm('t-1', () => settings);
        editor.open();
        editor.form.kpi_weight = '80';
        editor.save();
        expect(sent).toHaveLength(0);
        expect(editor.errorOf('name')).toBeTruthy();
        expect(editor.errorOf('kpi_weight')).toContain('100');

        useCycleActions('t-1', () => 4).advance('goal_setting');
        expect(sent[0]).toMatchObject({
            url: '/performance/cycles/4/advancements',
            data: { tenant: 't-1', status: 'goal_setting' },
        });
    });

    it('asks for all five levels of a competency', () => {
        const library = useCompetencies('t-1');
        library.open();
        library.form.name = 'Kerja sama';
        library.save();
        expect(sent).toHaveLength(0);
        expect(library.errorOf('levels')).toBeTruthy();
    });
});

describe('performance rules on the page', () => {
    it('writes numbers the Indonesian way and fills a bar to a hundred at most', () => {
        expect(number('5000000000')).toBe('5.000.000.000');
        expect(number('99.5')).toBe('99,5');
        expect(bar('120')).toBe(100);
        expect(measureSentence({ ...goal.measures[0], direction: 'binary', actual: null })).toContain('belum diisi');
    });

    it('asks for what a goal of each level needs', () => {
        const draft = goalDraft(null);
        draft.title = 'x';
        draft.measures[0].target = '0';
        expect(goalProblems(draft, 'company')).toEqual({ measures: expect.any(String) });
        draft.measures[0].direction = 'binary';
        expect(goalProblems(draft, 'department')).toEqual({ department: expect.any(String) });
        expect(goalPayload(draft, 'company')).toMatchObject({ weight: 0, measures: [{ target: null }] });
    });

    it('moves a cycle only as far as has been built', () => {
        expect(nextStep('draft')?.status).toBe('goal_setting');
        expect(nextStep('goal_setting')?.status).toBe('in_progress');
        expect(nextStep('in_progress')?.status).toBe('review');
        expect(nextStep('review')?.status).toBe('calibration');
        expect(nextStep('calibration')?.status).toBe('published');
        expect(nextStep('published')?.status).toBe('closed');
        expect(nextStep('closed')).toBeNull();
        expect(cycleProblems(cycleDraft(cycle, settings))).toEqual({});
    });
});

const communication = {
    competency_id: 1,
    target: 'all' as const,
    target_name: '',
    name: 'Komunikasi',
    description: '',
    levels: ['Jarang jelas', 'b', 'c', 'd', 'e'],
};

const task = {
    id: 31,
    employee_id: 5,
    name: 'Budi Santoso',
    relation: 'peer' as const,
    submitted: false,
    started: false,
};

const form = {
    tenant: 't-1',
    cycle: { ...cycle, status: 'review' as const },
    review: task,
    open: true,
    competencies: [communication],
    answers: null,
    goals: null,
    self_assessment: null,
};

const scored: ScoreRow = {
    employee_id: 5,
    name: 'Budi Santoso',
    number: 'E-1',
    department: 'Operasional',
    kpi: '4.3333',
    competency: '4.02',
    raw_score: '4.2393',
    calibrated_score: null,
    final_score: '4.2393',
    potential: 'medium',
    calibrated_potential: null,
    final_potential: 'medium',
    box_number: 6,
    revision: 0,
    acknowledged_on: null,
    groups: [{ group: 'colleagues', responses: 5, score: '2.8' }],
};

describe('review pages', () => {
    it('lists what a person has to review and how far each is', async () => {
        const shown = await text(MyReviewsPage, {
            tenant: 't-1',
            has_record: true,
            cycles: [{ ...cycle, status: 'review' }],
            cycle: { ...cycle, status: 'review' },
            reviews: [task, { ...task, id: 32, name: 'Andi Pratama', relation: 'manager', submitted: true }],
        });

        expect(shown).toContain('Sebagai rekan');
        expect(shown).toContain('Belum diisi');
        expect(shown).toContain('Terkirim');
        expect(shown).toContain('1 belum dikirim');
    });

    it('tells a peer the answers carry no name, and a manager that theirs do', async () => {
        const peer = await text(ReviewFormPage, form);
        expect(peer).toContain('Tanpa nama');
        expect(peer).toContain('1 · A');
        expect(peer).toContain('Jarang jelas');
        expect(peer).toContain('Simpan draf');
        expect(peer).toContain('Kirim penilaian');

        const manager = await text(ReviewFormPage, {
            ...form,
            review: { ...task, relation: 'manager' },
            goals: { status: 'approved', progress: '100', goals: [goal] },
            self_assessment: { ratings: [{ competency_id: 1, score: 4, comment: 'Sudah baik' }], summary: '' },
        });
        expect(manager).toContain('Atas nama Anda');
        expect(manager).toContain('Capaian target');
        expect(manager).toContain('Tiket selesai');
        expect(manager).toContain('4 · D');
        expect(manager).toContain('Sudah baik');
    });

    it('shows nothing of an anonymous review once it is sent', async () => {
        const shown = await text(ReviewFormPage, {
            ...form,
            review: { ...task, submitted: true },
            open: false,
        });

        expect(shown).toContain('Sudah dikirim');
        expect(shown).toContain('tidak bisa dibuka lagi');
        expect(shown).not.toContain('Kirim penilaian');
        expect(shown).not.toContain('Jarang jelas');
    });

    it('asks for peers only while the list is open', async () => {
        const props = {
            tenant: 't-1',
            has_record: true,
            cycles: [cycle],
            cycle,
            open: true,
            takes_part: true,
            max_peers: 10,
            proposals: [{ id: 3, name: 'Citra Ayu', status: 'proposed' }],
            candidates: [{ id: 6, name: 'Dewi Lestari', number: 'E-4' }],
            team: [
                {
                    employee_id: 8,
                    name: 'Fina Amalia',
                    manager: 'Budi Santoso',
                    proposals: [{ id: 4, name: 'Eko Wibowo', status: 'proposed' }],
                },
            ],
        };
        const open = await text(PeerProposalsPage, props);
        expect(open).toContain('Kirim usulan');
        expect(open).toContain('Tarik');
        expect(open).toContain('Setujui');
        expect(open).toContain('Dewi Lestari');

        const closed = await text(PeerProposalsPage, { ...props, open: false });
        expect(closed).toContain('sudah ditutup');
        expect(closed).not.toContain('Kirim usulan');
        expect(closed).not.toContain('Setujui');
    });

    it('shows HR only counts until reviews close, then the scores and what may be quoted', async () => {
        const completion = [
            {
                employee_id: 5,
                name: 'Budi Santoso',
                own: true,
                manager: false,
                peers_sent: 2,
                peers: 3,
                subordinates_sent: 0,
                subordinates: 0,
            },
        ];
        const running = await text(ResultsPage, {
            tenant: 't-1',
            cycle: { ...cycle, status: 'review' },
            ready: false,
            completion,
            results: [],
            sheet: null,
        });
        expect(running).toContain('rekan 2/3');
        expect(running).toContain('baru tampil setelah penilaian ditutup');
        expect(running).not.toContain('Akhir');

        const closed = await text(ResultsPage, {
            tenant: 't-1',
            cycle: { ...cycle, status: 'calibration' },
            ready: true,
            completion,
            results: [scored],
            sheet: {
                employee: scored,
                competencies: [
                    {
                        competency_id: 1,
                        name: 'Komunikasi',
                        score: '4.02',
                        groups: [{ group: 'colleagues', score: '2.8' }],
                        comments: [{ group: 'colleagues', text: 'Membantu tim' }],
                    },
                ],
                summaries: [],
                history: [],
                response: null,
            },
        });
        expect(closed).toContain('Akhir 4,2393');
        expect(closed).toContain('Belum pernah diubah');
        expect(closed).toContain('Rekan dan bawahan: 5 jawaban');
        expect(closed).toContain('Membantu tim');
    });
});

describe('review forms', () => {
    it('keeps a partial draft, and sends only a whole review after asking', () => {
        const filling = useReviewForm('t-1', 31, [communication], null);
        filling.ask();
        expect(filling.sending.value).toBe(false);
        expect(filling.error.value).toContain('setiap kompetensi');

        filling.save();
        expect(sent[0]).toMatchObject({
            verb: 'put',
            url: '/performance/my-reviews/31',
            data: { tenant: 't-1', answers: [{ competency_id: 1, score: null }] },
        });

        filling.form.ratings[0].score = '4';
        filling.ask();
        expect(filling.sending.value).toBe(true);
        filling.send();
        expect(sent[1]).toMatchObject({
            verb: 'post',
            url: '/performance/my-reviews/31/submission',
            data: { answers: [{ competency_id: 1, score: 4 }], summary: '' },
        });
    });

    it('fills the form with what was kept', () => {
        const kept = { ratings: [{ competency_id: 1, score: 3, comment: 'ok' }], summary: 'ringkas' };

        expect(reviewDraft([communication], kept)).toEqual({
            ratings: [{ competency_id: 1, score: '3', comment: 'ok' }],
            summary: 'ringkas',
        });
    });

    it('asks, answers and withdraws peers with the tenant of the page', () => {
        const peers = usePeers('t-1');
        peers.form.peer_ids = [6];
        peers.propose(4);
        peers.decide(3, false);
        peers.withdraw(3);

        expect(sent.map((one) => [one.verb, one.url])).toEqual([
            ['post', '/performance/cycles/4/peer-proposals'],
            ['put', '/performance/peer-proposals/3'],
            ['delete', '/performance/peer-proposals/3'],
        ]);
        expect(sent[1].data).toEqual({ tenant: 't-1', approved: false });
    });
});

const calibrated: ScoreRow = {
    ...scored,
    calibrated_score: '3.4',
    final_score: '3.4',
    box_number: 5,
    revision: 2,
};

const change = {
    by: 'Fina Amalia',
    made_on: '2027-07-10',
    score_before: '4.2393',
    score_after: '3.4',
    potential_before: 'medium' as const,
    potential_after: 'medium' as const,
    reason: 'Disetarakan dengan tim lain',
};

const unscored: ScoreRow = {
    ...scored,
    employee_id: 8,
    name: 'Eko Wibowo',
    raw_score: null,
    final_score: null,
    box_number: null,
};

const spread = [
    {
        department: 'Operasional',
        scored: 1,
        unscored: 1,
        average_raw: '4.2393',
        average_final: '3.4',
        low: 0,
        medium: 1,
        high: 0,
    },
];

const published = { ...cycle, status: 'published' as const };

const myResult = {
    final_score: '3.4',
    kpi: '4.3333',
    competency: '4.02',
    calibrated: true,
    published_on: '2027-07-20',
    acknowledged_on: null,
    response: null,
    groups: [{ group: 'colleagues' as const, responses: 5, score: '2.8' }],
    competencies: [],
    summaries: [{ group: 'manager' as const, text: 'Pertahankan' }],
};

describe('calibration and result pages', () => {
    it('shows the committee raw beside final, the spread, the boxes and why it changed', async () => {
        const shown = await text(CalibrationPage, {
            tenant: 't-1',
            cycles: [{ id: 4, name: cycle.name, status: 'calibration' }],
            cycle: { ...cycle, status: 'calibration' },
            departments: ['Operasional'],
            rows: [calibrated, unscored],
            distribution: spread,
            person: {
                employee: calibrated,
                competencies: [],
                summaries: [],
                history: [change],
                response: null,
            },
        });

        expect(shown).toContain('Skor mentah 4,2393');
        expect(shown).toContain('akhir 3,4');
        expect(shown).toContain('Alasan (wajib)');
        expect(shown).toContain('Alasan: Disetarakan dengan tim lain');
        expect(shown).toContain('Rata-rata mentah 4,2393');
        expect(shown).toContain('Pemain inti (1)');
        expect(shown).toContain('Belum dipetakan (1)');
        expect(shown).toContain('belum punya skor');
    });

    it('says there is nothing to calibrate to whoever is on no committee', async () => {
        const shown = await text(CalibrationPage, {
            tenant: 't-1',
            cycles: [],
            cycle: null,
            departments: null,
            rows: [],
            distribution: [],
            person: null,
        });

        expect(shown).toContain('Tidak ada yang menunggu kalibrasi Anda');
    });

    it('shows a person the published result and asks them to say it was read, once', async () => {
        const props = { tenant: 't-1', has_record: true, cycles: [published], cycle: published, result: myResult };
        const open = await text(MyResultPage, props);
        expect(open).toContain('3,4');
        expect(open).toContain('disesuaikan dalam kalibrasi');
        expect(open).toContain('Pertahankan');
        expect(open).toContain('Tanggapan (opsional)');
        expect(open).not.toContain('kotak');
        expect(open).not.toContain('Potensi');

        const done = await text(MyResultPage, {
            ...props,
            result: { ...myResult, acknowledged_on: '2027-07-21', response: 'Saya terima' },
        });
        expect(done).toContain('Anda mengakui sudah membaca');
        expect(done).toContain('Saya terima');
        expect(done).not.toContain('Tanggapan (opsional)');

        const none = await text(MyResultPage, { ...props, cycles: [], cycle: null, result: null });
        expect(none).toContain('Belum ada hasil yang terbit');
    });

    it('places a team in the nine boxes', async () => {
        const shown = await text(NineBoxPage, {
            tenant: 't-1',
            company: false,
            cycles: [published],
            cycle: published,
            rows: [calibrated],
        });

        expect(shown).toContain('tim Anda');
        expect(shown).toContain('Pemain inti (1)');
        expect(shown).toContain('Bintang (0)');
        expect(shown).not.toContain('Belum dipetakan');
    });

    it('reports to HR with every section, and to a manager without what only HR reads', async () => {
        const reports = {
            goals: [{ department: 'Operasional', participants: 2, with_goals: 2, approved: 1, progress: '80' }],
            reviews: [],
            responses: null,
            distribution: null,
            gaps: null,
            results: null,
        };
        const actions = [
            {
                owner_employee_id: 5,
                name: 'Budi Santoso',
                open: 2,
                overdue: 1,
                oldest_open_days: 12,
                done: 3,
                done_late: 0,
            },
        ];
        const team = await text(ReportsPage, {
            tenant: 't-1',
            company: false,
            has_audience: true,
            cycles: [cycle],
            cycle,
            reports,
            actions,
        });
        expect(team).toContain('Penyelesaian target');
        expect(team).toContain('tertua 12 hari');
        expect(team).not.toContain('Selisih antar penilai');
        expect(team).not.toContain('Tingkat respons 360');
        expect(team).not.toContain('Hasil per orang');

        const hr = await text(ReportsPage, {
            tenant: 't-1',
            company: true,
            has_audience: true,
            cycles: [published],
            cycle: published,
            actions: [],
            reports: {
                ...reports,
                responses: [{ relation: 'peer', asked: 7, sent: 1, rate: '14.2857' }],
                distribution: spread,
                gaps: [
                    {
                        manager_employee_id: 2,
                        name: 'Andi Pratama',
                        rated: 3,
                        average: '4.1',
                        from_company: '+0.4',
                        self_gap: '-0.2',
                    },
                ],
                results: [calibrated],
            },
        });
        expect(hr).toContain('Selisih antar penilai atasan');
        expect(hr).toContain('Tingkat respons 360');
        expect(hr).toContain('14,3%');
        expect(hr).toContain('Hasil per orang');
        expect(hr).toContain('Belum ada data.');
    });
});

describe('calibration forms', () => {
    it('sends a change only with a reason and a score on the scale, with the revision read', () => {
        const change = useCalibrationForm('t-1', 4, () => calibrated);
        expect(calibrationDraft(calibrated).score).toBe('3,4');
        change.save();
        expect(sent).toHaveLength(0);
        expect(change.errorOf('calibration_reason')).toBeTruthy();

        change.form.calibration_reason = 'Disetarakan';
        change.form.score = '7';
        change.save();
        expect(sent).toHaveLength(0);
        expect(change.errorOf('score')).toBeTruthy();

        change.form.score = '3,5';
        change.save();
        expect(sent[0]).toMatchObject({
            verb: 'put',
            url: '/performance/cycles/4/calibrations/5',
            data: { tenant: 't-1', score: '3.5', potential: null, calibration_reason: 'Disetarakan', revision: 2 },
        });
    });

    it('keeps what was typed when another member saved first, until the newest version is asked for', async () => {
        const row = reactive({ ...calibrated });
        const change = useCalibrationForm('t-1', 4, () => row);

        // Nothing typed yet: the other member's change is taken in.
        Object.assign(row, { revision: 3, calibrated_score: '3' });
        await nextTick();
        expect(change.form.score).toBe('3');

        change.form.score = '3,5';
        change.form.calibration_reason = 'Disetarakan';
        Object.assign(row, { revision: 4, calibrated_score: '2' });
        await nextTick();
        expect(change.form.score).toBe('3,5');
        expect(change.outdated.value).toBe(true);
        change.save();
        // Still the version it was written against, so the server refuses it again.
        expect(sent[0]).toMatchObject({ data: { revision: 3, score: '3.5' } });

        change.reload();
        expect([change.form.score, change.form.calibration_reason]).toEqual(['2', '']);
        expect(change.outdated.value).toBe(false);
    });

    it('appoints a member with departments, rates a potential and acknowledges', () => {
        const committee = useCommittee('t-1', () => 4);
        committee.save();
        expect(sent).toHaveLength(0);
        expect(committee.error.value).toBeTruthy();

        committee.form.employee_id = '8';
        committee.form.all_departments = false;
        committee.save();
        expect(sent).toHaveLength(0);

        committee.toggle('Operasional', true);
        committee.save();
        usePotential('t-1', () => 4).rate(5, '');
        const answer = useAcknowledgement('t-1', 4);
        answer.form.response_text = 'Baik';
        answer.send();

        expect(sent.map((one) => [one.verb, one.url])).toEqual([
            ['post', '/performance/cycles/4/committee'],
            ['put', '/performance/cycles/4/potentials/5'],
            ['post', '/performance/my-result/4/acknowledgement'],
        ]);
        expect(sent[0].data).toEqual({
            tenant: 't-1',
            employee_id: 8,
            all_departments: false,
            departments: ['Operasional'],
        });
        expect(sent[1].data).toEqual({ tenant: 't-1', potential: null });
        expect(sent[2].data).toEqual({ tenant: 't-1', response_text: 'Baik' });
        expect(boxName(null)).toBe('belum dipetakan');
    });
});

describe('opening reviews', () => {
    const named = (count: number, over: Partial<Member>): Member[] =>
        Array.from({ length: count }, (_, index) => {
            const number = String(index + 1).padStart(2, '0');

            return { ...member, employee_id: index + 1, name: `Peserta ${number}`, number: `E-${number}`, ...over };
        });

    async function asked(members: Member[], over: Partial<CycleSettings> = {}) {
        dialogs.drawn = true;
        const shown = await text(CyclePage, {
            tenant: 't-1',
            cycle: { ...cycle, settings: { ...settings, ...over } },
            members,
            goals: [],
            parents: [],
            eligible: [],
            competencies: [],
            library: [],
            departments: [],
            branches: [],
            positions: [],
            committee: [],
            candidates: [],
        });

        return shown.match(/\[Buka penilaian\?\](.*?)Tahap tidak bisa dimundurkan\./)?.[1] ?? '';
    }

    it('says who has no approved goals, ten by name, and what that costs them', async () => {
        const approved = { ...member, employee_id: 90, name: 'Sudah Setuju', plan_status: 'approved' as const };
        const gone = { ...member, employee_id: 91, name: 'Sudah Keluar', has_left: true };

        const shown = await asked([...named(12, { plan_status: 'draft' }), approved, gone]);

        expect(shown).toContain('12 peserta belum punya target yang disetujui');
        expect(shown).toContain('Peserta 01, Peserta 02');
        expect(shown).toContain('Peserta 10, dan 2 lainnya');
        expect(shown).not.toContain('Peserta 11');
        expect(shown).not.toContain('Sudah Setuju');
        expect(shown).not.toContain('Sudah Keluar');
        expect(shown).toContain('tidak akan mendapat nilai akhir');
    });

    it('names everyone when there are few, returned and waiting plans too', async () => {
        const [first, second] = [
            { ...member, employee_id: 1, name: 'Ani', plan_status: 'returned' as const },
            { ...member, employee_id: 2, name: 'Budi', plan_status: 'submitted' as const },
        ];

        const shown = await asked([first!, second!]);

        expect(shown).toContain('2 peserta belum punya target yang disetujui: Ani, Budi.');
        expect(shown).not.toContain('lainnya');
    });

    it('warns of nothing when every plan is approved, or goals carry no weight', async () => {
        expect(await asked(named(2, { plan_status: 'approved' }))).not.toContain('nilai akhir');
        expect(
            await asked(named(2, { plan_status: 'draft' }), { kpi_weight: 0, competency_weight: 100 }),
        ).not.toContain('nilai akhir');
    });
});
