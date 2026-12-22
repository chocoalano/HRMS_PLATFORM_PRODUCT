/** What the conversion and onboarding pages show, and what their forms send. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { useConversion, useTaskActions, useTemplates } from '../composables/useOnboarding';
import {
    conversionDraft,
    conversionPayload,
    conversionProblems,
    dueSentence,
    ordered,
    readinessVariant,
    templateProblem,
    withoutItem,
} from '../schemas/onboarding';
import type { ConversionSuggestion, Match, OnboardingTask, ReadyRow, TemplateItem } from '../types/onboarding';
import ConversionPage from './ats/Conversion.vue';
import OnboardingPage from './ats/Onboarding.vue';
import OnboardingEmployeePage from './ats/OnboardingEmployee.vue';
import OnboardingTasksPage from './ats/OnboardingTasks.vue';
import OnboardingTemplatesPage from './ats/OnboardingTemplates.vue';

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
            form.post = (url: string) => {
                const data = Object.fromEntries(Object.keys(fields).map((key) => [key, form[key]]));
                sent.push({ verb: 'post', url, data: shape(data) });
            };

            return form;
        },
    };
});

async function text(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/\s+/g, ' ');
}

const suggestion: ConversionSuggestion = {
    full_name: 'Siti Aminah',
    email: 'siti@contoh.com',
    phone: null,
    birth_date: null,
    department: 'Operasional',
    position: 'Kasir Senior',
    hire_date: '2027-01-04',
    salary: 6_000_000,
};

const match = (over: Partial<Match> = {}): Match => ({
    id: 7,
    number: 'E-007',
    name: 'Siti Lama',
    how: 'email',
    former: false,
    ...over,
});

const conversion = (over: Record<string, unknown> = {}) => ({
    tenant: 't-1',
    subject: {
        application_id: 3,
        candidate_name: 'Siti Aminah',
        has_cv: true,
        requisition_id: 2,
        requisition_number: 'PTK-2026-0001',
        requisition_title: 'Kasir',
    },
    suggestion,
    matches: [],
    blocked: null,
    offer_accepted: true,
    conversion_id: null,
    departments: ['Operasional'],
    positions: [],
    today: '2026-12-17',
    can: { create: true, link: true, sensitive: true, payroll: true },
    ...over,
});

const task = (over: Partial<OnboardingTask> = {}): OnboardingTask => ({
    id: 1,
    conversion_id: 4,
    title: 'Siapkan laptop',
    group: 'it',
    kind: 'laptop',
    due_on: '2027-01-03',
    late: false,
    done: false,
    done_at: null,
    owner_employee_id: 9,
    owner: 'Eko Saputra',
    requires_evidence: true,
    waiting: [],
    note: null,
    amount: null,
    evidence_name: null,
    employee: 'Siti Aminah',
    start_date: '2027-01-04',
    ...over,
});

const item = (title: string, depends_on: number[] = []): TemplateItem => ({
    title,
    group: 'it',
    kind: 'other',
    due_days: 0,
    owner_employee_id: null,
    requires_evidence: false,
    depends_on,
});

beforeEach(() => {
    sent.length = 0;
});

describe('the rules of the conversion form', () => {
    it('links when someone on record still works here, and offers both ways for one who left', () => {
        expect(conversionDraft(suggestion, [match()]).mode).toBe('link');
        expect(conversionDraft(suggestion, [match()]).employee_id).toBe('7');
        expect(conversionDraft(suggestion, [match({ former: true })]).mode).toBe('create');
        expect(conversionDraft(suggestion, []).salary).toBe('6000000');
    });

    it('starts the record with a foreign number still read as foreign', () => {
        expect(conversionDraft({ ...suggestion, phone: '8613800138000' }, []).phone).toBe('+8613800138000');
        expect(conversionDraft(suggestion, []).phone).toBe('');
    });

    it('asks for what a new record needs, and for the word when there is no offer', () => {
        const draft = conversionDraft(suggestion, []);
        expect(Object.keys(conversionProblems(draft, { matches: [], offerAccepted: false })).sort()).toEqual([
            'confirm_no_offer',
            'employee_number',
            'employment_type',
        ]);
        Object.assign(draft, { employee_number: 'E-100', employment_type: 'contract', nik: '123' });
        const problems = conversionProblems(draft, { matches: [match({ former: true })], offerAccepted: true });
        expect(Object.keys(problems).sort()).toEqual(['confirm_former', 'contract_end', 'nik']);
    });

    it('sends only the way chosen, and nothing left empty', () => {
        const draft = conversionDraft(suggestion, []);
        Object.assign(draft, { employee_number: 'E-100', employment_type: 'permanent', contract_end: '2027-12-31' });
        const created = conversionPayload(draft);
        expect(created.employee_number).toBe('E-100');
        expect(created).not.toHaveProperty('contract_end');
        expect(created).not.toHaveProperty('employee_id');
        expect(created).not.toHaveProperty('gender');

        const linked = conversionPayload({ ...draft, mode: 'link', employee_id: '7' });
        expect(linked.employee_id).toBe('7');
        expect(linked).not.toHaveProperty('full_name');
        expect(linked.hire_date).toBe('2027-01-04');
    });

    it('takes a salary typed with thousands dots as the whole number it is', () => {
        const draft = { ...conversionDraft(suggestion, []), salary: '7.500.000' };

        expect(conversionProblems(draft, { matches: [], offerAccepted: true })).not.toHaveProperty('salary');
        expect(conversionPayload(draft).salary).toBe('7500000');
        expect(
            conversionProblems({ ...draft, salary: '7,5' }, { matches: [], offerAccepted: true }).salary,
        ).toBeTruthy();
    });

    it('sends the form once it holds together', () => {
        const form = useConversion(
            't-1',
            () => 3,
            () => ({ suggestion, matches: [], offerAccepted: true }),
        );
        form.convert();
        expect(sent).toEqual([]);
        expect(form.errorOf('employee_number')).toBe('Isi nomor karyawan.');

        Object.assign(form.form, { employee_number: 'E-100', employment_type: 'permanent' });
        form.convert();
        expect(sent[0].url).toBe('/ats/applications/3/conversion');
        expect(sent[0].data).toMatchObject({ tenant: 't-1', mode: 'create', full_name: 'Siti Aminah' });
    });
});

describe('tasks and templates', () => {
    it('keeps a task that wants proof until a file is chosen', () => {
        const actions = useTaskActions('t-1');
        actions.ask(task());
        actions.confirm();
        expect(sent).toEqual([]);
        expect(actions.fileError.value).toBe('Unggah berkas bukti tugas ini.');

        actions.ask(task({ requires_evidence: false }));
        actions.form.note = '  ';
        actions.confirm();
        expect(sent).toEqual([{ verb: 'post', url: '/ats/onboarding-tasks/1/completion', data: { tenant: 't-1' } }]);
    });

    it('gives a task to someone, or to nobody', () => {
        const actions = useTaskActions('t-1');
        actions.assign(task(), '12');
        actions.assign(task(), '');
        expect(sent.map((one) => one.data)).toEqual([{ tenant: 't-1', owner_employee_id: 12 }, { tenant: 't-1' }]);
    });

    it('puts open work first and the earliest due at the top', () => {
        const shown = ordered([
            task({ id: 1, done: true, due_on: '2027-01-01' }),
            task({ id: 2, due_on: '2027-01-05' }),
            task({ id: 3, due_on: '2027-01-02' }),
        ]);
        expect(shown.map((one) => one.id)).toEqual([3, 2, 1]);
    });

    it('keeps dependencies on the same tasks when one is taken out', () => {
        const left = withoutItem([item('a'), item('b', [1]), item('c', [1, 2])], 1);
        expect(left.map((one) => [one.title, one.depends_on])).toEqual([
            ['b', []],
            ['c', [1]],
        ]);
    });

    it('says when a task is due and what a template lacks', () => {
        expect(dueSentence(-3)).toBe('3 hari sebelum mulai');
        expect(dueSentence(0)).toBe('Pada hari pertama');
        expect(readinessVariant('late')).toBe('destructive');
        expect(templateProblem({ name: '', items: [item('a')] })).toBe('Isi nama templatnya.');
        expect(templateProblem({ name: 'IT', items: [item(' ')] })).toBe('Setiap tugas perlu judul.');
        expect(templateProblem({ name: 'IT', items: [item('a')] })).toBeNull();
    });

    it('saves a copy without touching what it started from, and removes by id', () => {
        const editor = useTemplates('t-1');
        const from = { id: null, department_id: null, name: 'IT', items: [item('a'), item('b', [1])] };
        editor.open(from);
        editor.form.items[1].depends_on.push(2);
        expect(from.items[1].depends_on).toEqual([1]);
        editor.save();
        expect(sent[0]).toMatchObject({ verb: 'post', url: '/ats/onboarding-templates' });
        editor.remove(5, () => {});
        expect(sent[1]).toEqual({ verb: 'delete', url: '/ats/onboarding-templates/5', data: { tenant: 't-1' } });
    });
});

describe('the pages', () => {
    it('shows who is already on record before anything is made', async () => {
        const html = await text(ConversionPage as Component, conversion({ matches: [match()] }));
        expect(html).toContain('Siti Lama');
        expect(html).toContain('Email sama');
        expect(html).toContain('hanya bisa ditautkan');
        expect(html).not.toContain('Nomor karyawan');
    });

    it('says only that they are on record to whoever may not see employee records', async () => {
        const working = await text(ConversionPage as Component, conversion({ on_record: 'working' }));
        expect(working).toContain('masih tercatat bekerja');
        expect(working).not.toContain('belum berhak menambah');
        const former = await text(ConversionPage as Component, conversion({ on_record: 'former' }));
        expect(former).toContain('Data baru tetap dibuat walaupun');

        const draft = conversionDraft(suggestion, []);
        const asked = (onRecord: 'former' | null) =>
            conversionProblems(draft, { matches: [], onRecord, offerAccepted: true });
        expect(asked('former')).toHaveProperty('confirm_former');
        expect(asked(null)).not.toHaveProperty('confirm_former');
    });

    it('says why it cannot be done, or that it has been', async () => {
        const blocked = await text(ConversionPage as Component, conversion({ blocked: 'Kursi lowongan penuh.' }));
        expect(blocked).toContain('Kursi lowongan penuh.');
        const done = await text(ConversionPage as Component, conversion({ conversion_id: 4 }));
        expect(done).toContain('Sudah menjadi karyawan');
        expect(done).not.toContain('Nomor karyawan');
    });

    it('offers nothing to someone who may not', async () => {
        const html = await text(
            ConversionPage as Component,
            conversion({ can: { create: false, link: false, sensitive: false, payroll: false } }),
        );
        expect(html).toContain('Anda belum berhak mengonversi');
    });

    it('asks for no identity number or file from whoever may not see them', async () => {
        const html = await text(
            ConversionPage as Component,
            conversion({ can: { create: true, link: true, sensitive: false, payroll: false } }),
        );
        expect(html).not.toContain('NIK');
        expect(html).not.toContain('Pindahkan CV');
        expect(html).toContain('menjadi tugas untuk tim payroll');
    });

    it('reads readiness across the board, and says when there is nobody', async () => {
        const row: ReadyRow = {
            conversion_id: 4,
            employee_id: 11,
            number: 'E-100',
            name: 'Siti Aminah',
            department: null,
            position: 'Kasir',
            start_date: '2027-01-04',
            waiting: true,
            left: false,
            email: 'done',
            laptop: 'late',
            access_card: 'missing',
            documents: 'open',
            orientation: 'open',
            done: 1,
            total: 4,
            late: 1,
        };
        const html = await text(OnboardingPage as Component, { tenant: 't-1', rows: [row], today: '2027-01-02' });
        expect(html).toContain('Laptop: Terlambat');
        expect(html).toContain('1 dari 4 selesai');
        const empty = await text(OnboardingPage as Component, { tenant: 't-1', rows: [], today: '2027-01-02' });
        expect(empty).toContain('Belum ada karyawan baru');
    });

    it('shows one person’s tasks, and what may be done for them', async () => {
        const html = await text(OnboardingEmployeePage as Component, {
            tenant: 't-1',
            conversion_id: 4,
            mode: 'created',
            start_date: '2027-01-04',
            employee: {
                id: 11,
                number: 'E-100',
                name: 'Siti Aminah',
                department: null,
                position: null,
                hire_date: '2027-01-04',
                waiting: true,
                left: false,
            },
            access_state: 'none',
            tasks: [task({ waiting: ['Buat email'] })],
            assignees: [],
            managers: [],
            can: { activate: true, invite: false, view_employee: false, payroll: false },
        });
        expect(html).toContain('Belum mulai');
        expect(html).toContain('Menunggu: Buat email');
        expect(html).toContain('Aktifkan sekarang');
        expect(html).not.toContain('Undang masuk');
        expect(html).not.toContain('Data karyawan');
    });

    it('tells an account with no record why it has no tasks', async () => {
        const html = await text(OnboardingTasksPage as Component, { tenant: 't-1', tasks: [], linked: false });
        expect(html).toContain('belum terhubung');
        const empty = await text(OnboardingTasksPage as Component, { tenant: 't-1', tasks: [], linked: true });
        expect(empty).toContain('Belum ada tugas');
    });

    it('lists the templates, the built-in one without a way to delete it', async () => {
        const html = await renderToString(
            createSSRApp({
                render: () =>
                    h(OnboardingTemplatesPage as Component, {
                        tenant: 't-1',
                        templates: [{ id: null, department_id: null, name: 'Templat bawaan', items: [item('a')] }],
                        departments: [],
                        assignees: [],
                    }),
            }),
        );
        expect(html).toContain('Templat bawaan');
        expect(html).toContain('Ubah Templat bawaan');
        expect(html).not.toContain('Hapus Templat bawaan');
    });
});
