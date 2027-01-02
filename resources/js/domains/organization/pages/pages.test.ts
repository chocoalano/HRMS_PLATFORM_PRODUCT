/** What each page says when there is nothing, when something is wrong or pending, and to whom. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { Person, PlacedPerson } from '../types';
import ChartPage from './organization/Chart.vue';
import StructurePage from './organization/Index.vue';
import ReportsPage from './organization/Reports.vue';
import TeamPage from './team/Index.vue';
import TimeZonePage from './organization/TimeZone.vue';

const inertia = vi.hoisted(() => ({
    errors: {} as Record<string, string>,
    processing: false,
    can: {} as Record<string, boolean>,
}));
/** The forms that only open on a button: a test says which is open when the page is drawn. */
const opened = vi.hoisted(() => ({ department: false, position: false, ending: null as number | null }));

// A dialog puts its content outside the page; drawn in place, what it says and does can be read.
vi.mock('@/shared/components/ui/alert-dialog', async () => {
    const { defineComponent, h } = await import('vue');
    const inline = defineComponent({
        setup:
            (_, { slots }) =>
            () =>
                h('div', slots.default?.()),
    });

    return Object.fromEntries(
        ['', 'Cancel', 'Content', 'Description', 'Footer', 'Header', 'Title', 'Trigger'].map((part) => [
            `AlertDialog${part}`,
            inline,
        ]),
    );
});

vi.mock('../composables/useStructureActions', async (original) => {
    const actual = await original<typeof import('../composables/useStructureActions')>();

    return {
        useStructureActions: (tenant: string) => {
            const actions = actual.useStructureActions(tenant);
            if (opened.department) {
                actions.startDepartment();
            }
            if (opened.position) {
                actions.startPosition();
            }

            return actions;
        },
    };
});

vi.mock('../composables/useReportingLines', async (original) => {
    const actual = await original<typeof import('../composables/useReportingLines')>();

    return {
        useReportingLines: (tenant: string) => {
            const lines = actual.useReportingLines(tenant);
            if (opened.ending !== null) {
                lines.startEnding(opened.ending);
            }

            return lines;
        },
    };
});

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h, reactive } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    h('a', { href: props.href }, slots.default?.()),
        }),
        router: { get: vi.fn() },
        usePage: () => ({
            flash: {},
            props: { auth: { can: inertia.can, user: { email: 'sari@example.test' } }, errors: inertia.errors },
        }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: inertia.errors,
                processing: inertia.processing,
                clearErrors: vi.fn(),
                post: vi.fn(),
                put: vi.fn(),
                delete: vi.fn(),
            }),
    };
});

const markup = (page: Component, props: Record<string, unknown>) =>
    renderToString(createSSRApp({ render: () => h(page, props) }));

/** The page's text as a person reads it. */
async function render(page: Component, props: Record<string, unknown>) {
    const html = await markup(page, props);

    return html
        .replace(/<!--.*?-->/g, '')
        .replace(/<[^>]+>/g, ' ')
        .replace(/\s+/g, ' ');
}

const andi: Person = {
    id: 1,
    number: 'E-1',
    name: 'Andi',
    department: null,
    position: 'Staf',
    branch: null,
    has_account: false,
};
const bela: Person = { ...andi, id: 2, number: 'E-2', name: 'Bela', has_account: true };
const placed = (person: Person, manager: number | null): PlacedPerson => ({
    ...person,
    manager_id: manager,
    matrix: [],
});

const structure = { tenant: 't', departments: [], positions: [], branches: [], people: [], can: { manage: true } };
const chart = { tenant: 't', date: '2026-12-14', people: [], pending: [], delegations: [], can: { manage: true } };
const reports = {
    date: '2026-12-14',
    people: [],
    positions: [],
    spans: [],
    matrix: [],
    exceptions: [],
    outside: [],
    has_lines: false,
    route: null,
};
const team = { tenant: 't', me: null, members: [], colleagues: [], delegations: [] };

beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date('2026-12-14T03:00:00Z'));
    inertia.errors = {};
    inertia.processing = false;
    inertia.can = {};
    opened.department = false;
    opened.position = false;
    opened.ending = null;
});

afterEach(() => {
    vi.useRealTimers();
});

describe('forms opened by a button', () => {
    it('shows the department form saving and what each field was refused for', async () => {
        opened.department = true;
        inertia.processing = true;
        inertia.errors = { code: 'Kode ini sudah dipakai.', name: 'Nama ini sudah dipakai.' };

        const text = await render(StructurePage, structure);

        expect(text).toContain('Menyimpan…');
        expect(text).toContain('Kode ini sudah dipakai.');
        expect(text).toContain('Nama ini sudah dipakai.');
    });

    it('shows the position form saving and what each field was refused for', async () => {
        opened.position = true;
        inertia.processing = true;
        inertia.errors = { title: 'Nama ini sudah dipakai.', department_id: 'Departemen tidak ditemukan.' };

        const text = await render(StructurePage, structure);

        expect(text).toContain('Menyimpan…');
        expect(text).toContain('Nama ini sudah dipakai.');
        expect(text).toContain('Departemen tidak ditemukan.');
    });

    it('holds a confirmation while it is being carried out', async () => {
        const delegated = {
            ...team,
            me: bela,
            colleagues: [andi, bela],
            delegations: [
                {
                    id: 3,
                    manager_id: 2,
                    delegate_id: 1,
                    starts_on: '2026-12-14',
                    ends_on: '2026-12-20',
                    reason: 'Cuti',
                },
            ],
        };
        expect(await markup(TeamPage, delegated)).not.toContain('aria-busy="true"');

        inertia.processing = true;
        const busy = await markup(TeamPage, delegated);

        expect(busy).toContain('Cabut delegasi ini?');
        expect(busy).toContain('aria-busy="true"');
    });

    it('shows the form that ends a dotted line saving and refused', async () => {
        opened.ending = 5;
        inertia.processing = true;
        inertia.errors = { last_day: 'Hari terakhir harus setelah garis mulai berlaku.' };
        const dotted = { ...placed(andi, null), matrix: [{ line_id: 5, manager_id: 2 }] };

        const text = await render(ChartPage, { ...chart, people: [dotted, placed(bela, null)] });

        expect(text).toContain('Menyimpan…');
        expect(text).toContain('Hari terakhir harus setelah garis mulai berlaku.');
    });
});

describe('team page without a record', () => {
    it('says what to ask for, and lets someone who may add employees do it', async () => {
        const theirs = await markup(TeamPage, team);
        expect(theirs).toContain('sari@example.test');
        expect(theirs).toContain('href="/dashboard"');
        expect(theirs).not.toContain('href="/employees/create"');

        inertia.can = { 'employees.create': true };

        expect(await markup(TeamPage, team)).toContain('href="/employees/create"');
    });
});

describe('structure page', () => {
    it('says who heads each department and lets it be chosen', async () => {
        const headed = {
            ...structure,
            people: [andi, bela],
            departments: [
                { id: 1, code: 'GDG', name: 'Gudang', parent_id: null, head_employee_id: 2, people: 0 },
                { id: 2, code: 'OPS', name: 'Operasional', parent_id: null, head_employee_id: null, people: 0 },
            ],
        };
        const listed = await render(StructurePage, headed);
        expect(listed).toContain('Kepala: Bela');
        expect(listed).toContain('Belum ada kepala');

        // Someone who left, or works in a branch the reader may not see, is not named.
        expect(await render(StructurePage, { ...headed, people: [andi] })).toContain(
            'Kepala tidak aktif atau di cabang lain',
        );

        opened.department = true;
        expect(await render(StructurePage, headed)).toContain('Kepala departemen');
    });

    it('invites those who may to add, and tells others who will', async () => {
        const mine = await render(StructurePage, structure);
        expect(mine).toContain('Belum ada departemen');
        expect(mine).toContain('Tambah departemen');
        expect(mine).toContain('Belum ada cabang');

        const theirs = await render(StructurePage, { ...structure, can: { manage: false } });
        expect(theirs).toContain('belum menambahkan departemen');
        expect(theirs).not.toContain('Tambah departemen');
    });

    it('says why something was not archived', async () => {
        inertia.errors = { department: 'Masih ada karyawan di sini.' };

        expect(await render(StructurePage, structure)).toContain('Masih ada karyawan di sini.');
    });
});

describe('chart page', () => {
    it('says when there is nobody, and when nobody has a manager', async () => {
        expect(await render(ChartPage, chart)).toContain('Belum ada karyawan');
        expect(await render(ChartPage, { ...chart, people: [placed(andi, null)] })).toContain('Belum ada garis atasan');
    });

    it('lists a report under their manager and what waits to be decided', async () => {
        const text = await render(ChartPage, {
            ...chart,
            people: [placed(andi, 2), placed(bela, null)],
            pending: [
                {
                    id: 9,
                    employee_id: 1,
                    manager_id: null,
                    kind: 'primary',
                    effective_from: '2027-01-01',
                    reason: 'Pindah tim',
                },
            ],
        });

        expect(text.indexOf('Bela')).toBeLessThan(text.indexOf('Andi'));
        expect(text).toContain('Menunggu persetujuan');
        expect(text).toContain('tanpa atasan');
        expect(text).toContain('Putuskan di halaman Persetujuan');
    });

    it('names someone still to start in a waiting line, and draws them only there', async () => {
        const text = await render(ChartPage, {
            ...chart,
            people: [placed(andi, null)],
            joining: [{ id: bela.id, number: bela.number, name: bela.name }],
            pending: [
                {
                    id: 9,
                    employee_id: bela.id,
                    manager_id: andi.id,
                    kind: 'primary',
                    effective_from: '2027-01-01',
                    reason: 'Anggota baru',
                },
            ],
        });

        expect(text).toContain('Bela (Belum mulai) →');
        expect(text).not.toContain('Sudah tidak bekerja');
    });

    it('offers no change to those who may only look, and shows what a form was refused for', async () => {
        const looking = await render(ChartPage, { ...chart, can: { manage: false } });
        expect(looking).not.toContain('Kirim usulan');
        expect(looking).not.toContain('Simpan delegasi');

        inertia.errors = { manager_id: 'Susunan ini membuat lingkaran atasan.' };
        inertia.processing = true;
        const refused = await render(ChartPage, chart);
        expect(refused).toContain('Susunan ini membuat lingkaran atasan.');
        expect(refused).toContain('Mengirim…');
    });
});

describe('reports page', () => {
    it('says what each empty report means', async () => {
        const text = await render(ReportsPage, reports);

        expect(text).toContain('Belum ada jabatan');
        expect(text).toContain('Ajukan garis atasan');
        expect(text).toContain('Semua data sesuai struktur.');
    });

    it('names those whose approvals would not arrive and the route tried', async () => {
        const text = await render(ReportsPage, {
            ...reports,
            people: [andi, bela],
            has_lines: true,
            exceptions: [{ employee_id: 1, problems: ['no_account'] }],
            route: { employee_id: 1, steps: [{ employee_id: 2, standing_in_for: null }], problems: [] },
        });

        expect(text).toContain('Penyetuju belum punya akun');
        expect(text).toContain('Persetujuan 1: Bela');
    });
});

describe('team page', () => {
    it('says what to do when the account is linked to no record', async () => {
        expect(await render(TeamPage, team)).toContain('belum tertaut ke data karyawan');
    });

    it('shows the team and lets the manager delegate', async () => {
        const text = await render(TeamPage, {
            ...team,
            me: bela,
            members: [{ ...andi, kind: 'primary', route: { steps: [], problems: ['no_manager'] } }],
        });

        expect(text).toContain('Anggota tim (1)');
        expect(text).toContain('Bawahan langsung');
        expect(text).toContain('Simpan delegasi');
        expect(text).not.toContain('Atasan yang berhalangan');
    });
});

describe('the time zone page', () => {
    const zone = { name: 'Asia/Jakarta', label: 'WIB - Asia/Jakarta (UTC+7)' };
    const setting = {
        tenant: 't',
        time_zone: zone,
        choices: [zone, { name: 'Asia/Makassar', label: 'WITA - Asia/Makassar (UTC+8)' }],
        fixed_periods: 0,
        now: '2026-12-16T23:30:00Z',
    };

    it('says which zone the company is in, what changes and what does not, and what day it is there', async () => {
        const text = await render(TimeZonePage, setting);

        expect(text).toContain('Zona waktu perusahaan');
        expect(text).toContain('Sekarang: WIB - Asia/Jakarta (UTC+7)');
        expect(text).toContain('Yang berubah, dan yang tidak');
        expect(text).toContain('Tanggal yang sudah tersimpan');
        expect(text).toContain('tidak berubah');
        // 23:30 UTC on the 16th is the 17th in Jakarta: the page says both days.
        expect(text).toContain('menurut UTC 16 Desember 2026');
        expect(text).toContain('17 Des 2026, 06.30 WIB');
        expect(text).not.toContain('Saya mengerti');
    });

    it('asks for a confirmation only while periods wait for finance, and says how many', async () => {
        const text = await render(TimeZonePage, { ...setting, fixed_periods: 2 });

        expect(text).toContain('Ada periode payroll yang belum selesai');
        expect(text).toContain('2 periode payroll masih terkunci');
        expect(text).toContain('Saya mengerti dan tetap ingin mengubah zona waktu.');
    });

    it('shows what the server refused, in the server’s words', async () => {
        inertia.errors = { time_zone: 'Zona waktu ini tidak dikenal. Pilih dari daftar.' };

        expect(await render(TimeZonePage, setting)).toContain('Zona waktu ini tidak dikenal. Pilih dari daftar.');
    });

    it('keeps the save button off until the zone is changed', async () => {
        const html = await markup(TimeZonePage, setting);

        expect(html).toMatch(/<button[^>]*disabled[^>]*>(<!--.*?-->|\s)*Simpan zona waktu/);
    });
});
