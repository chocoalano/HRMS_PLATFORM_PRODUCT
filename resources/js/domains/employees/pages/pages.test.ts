/** What each page says when there is nothing, when something is wrong or pending, and to whom. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import EmploymentCard from '../components/EmploymentCard.vue';
import HistoryCard from '../components/HistoryCard.vue';
import type { Employee } from '../types';
import AssetsPage from './company-assets/Index.vue';
import TemplatesPage from './document-templates/Index.vue';
import AccessLogPage from './employee-access-logs/Index.vue';
import ApprovalsPage from './employment-approvals/Index.vue';
import ImportPage from './employee-imports/Create.vue';
import ReconciliationPage from './employee-reconciliations/Index.vue';
import ReportPage from './employee-reports/Index.vue';
import ExportForm from '../components/ExportForm.vue';
import FormPage from './employees/Form.vue';
import IdentityPage from './employees/Identity.vue';
import IndexPage from './employees/Index.vue';
import ShowPage from './employees/Show.vue';
import ChangeRequestForm from '../components/ProfileChangeForm.vue';
import PeoplePage from './people/Index.vue';
import PersonPage from './people/Edit.vue';
import ChangeReviewPage from './profile-changes/Show.vue';
import ChangeQueuePage from './profile-changes/Index.vue';
import ProfilePage from './profiles/Show.vue';
import LetterPage from './signature-requests/Show.vue';

const inertia = vi.hoisted(() => ({
    errors: {} as Record<string, string>,
    processing: false,
    can: {} as Record<string, boolean>,
    platformAdmin: false,
    url: '/',
}));

/** The change being called off, whose form only opens on a button. */
const calling = vi.hoisted(() => ({ off: null as number | null }));

vi.mock('../composables/useEmploymentActions', async (original) => {
    const actual = await original<typeof import('../composables/useEmploymentActions')>();

    return {
        useEmploymentActions: (...given: Parameters<typeof actual.useEmploymentActions>) => {
            const actions = actual.useEmploymentActions(...given);
            if (calling.off !== null) {
                actions.startCancelling(calling.off);
            }

            return actions;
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
            url: inertia.url,
            props: { auth: { can: inertia.can, is_admin: inertia.platformAdmin }, errors: inertia.errors },
        }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: inertia.errors,
                hasErrors: Object.keys(inertia.errors).length > 0,
                processing: inertia.processing,
                clearErrors: vi.fn(),
                post: vi.fn(),
                put: vi.fn(),
                delete: vi.fn(),
            }),
    };
});

/** The page's text as a person reads it: the markup's comments and tags taken out. */
async function render(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return {
        html,
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

const employee: Employee = {
    id: 1,
    employee_number: 'E-001',
    full_name: 'Sari Dewi',
    email: 'sari@example.test',
    phone: null,
    birth_date: null,
    gender: null,
    department: null,
    position: null,
    hire_date: null,
    status: 'active',
    address: null,
    user_id: null,
    created_at: '',
    updated_at: '',
};
const noIdentity = {
    nik: null,
    npwp: null,
    bpjs_health: null,
    bpjs_employment: null,
    ptkp_status: null,
    bank_name: null,
    bank_account: null,
    bank_holder: null,
};
const identityForm = {
    tenant: 'tenant-1',
    employee: { id: 1, employee_number: 'E-001', full_name: 'Sari Dewi' },
    identity: { ...noIdentity, nik: '3201123456780004' },
    ptkp_statuses: ['TK/0', 'K/1'],
};
const statuses = [
    { value: 'active', label: 'Aktif' },
    { value: 'inactive', label: 'Tidak aktif' },
    { value: 'terminated', label: 'Berhenti' },
    { value: 'resigned', label: 'Mengundurkan diri' },
];
const noStructure = { departments: [], positions: [] };
const nothing = { create: false, update: false, delete: false, invite: false, sensitive: false };
const everything = { create: true, update: true, delete: true, invite: true, sensitive: true };
const emptyList = {
    tenant: 'tenant-1',
    employees: { data: [], links: [], from: null, to: null, total: 0, current_page: 1, last_page: 1 },
    filters: { q: null, status: null, department: null, page: null },
    counts: { all: 0, active: 0, inactive: 0, terminated: 0, resigned: 0 },
    statuses,
    unrevoked: [],
    can: nothing,
};
const record = {
    tenant: 'tenant-1',
    employee,
    account: null,
    candidates: null,
    access: { state: 'none', message: null },
    email_problem: null,
    identity: null,
    employment: { current: null, history: [] },
    employment_choices: { departments: [], positions: [], branches: [], people: [] },
    assets: [],
    documents: [],
    history: [],
    available_assets: [],
    signatures: null,
    offboarding: null,
    can: nothing,
};

const identityCard = { id: 5, kind: 'ktp', name: 'KTP Sari.pdf', size: 204800, expires_on: null };
const permit = { id: 6, kind: 'kitas', name: 'kitas.pdf', size: 1024, expires_on: '2027-01-15' };
const documents = [identityCard, permit];

const heldLaptop = {
    id: 1,
    kind: 'laptop',
    name: 'ThinkPad T14',
    serial: 'SN-1',
    condition: 'Baru',
    handed_over_on: '2026-04-01',
    returned_on: null,
    return_condition: null,
};
const returnedCard = {
    ...heldLaptop,
    id: 2,
    kind: 'access_card',
    name: 'Kartu lobi',
    serial: null,
    returned_on: '2026-05-02',
    return_condition: 'Baik',
};
const assets = [heldLaptop, returnedCard];

const agreement = {
    movement: 'renewal',
    branch: null,
    manager_id: null,
    prorate: false,
    affects_salary: false,
    decision_note: null,
    position: null,
    department: null,
    contract_end: null,
    cancel_reason: null,
};
const running = {
    ...agreement,
    id: 1,
    employment_type: 'contract',
    contract_end: '2027-03-31',
    effective_date: '2026-04-01',
    reason: 'Kontrak pertama',
    state: 'applied',
};
const coming = {
    ...agreement,
    id: 2,
    employment_type: 'permanent',
    position: 'Manajer',
    effective_date: '2027-04-01',
    reason: 'Diangkat tetap',
    state: 'waiting',
};
const employment = { current: running, history: [coming, running] };

describe('employee pages', () => {
    beforeEach(() => {
        inertia.errors = {};
        inertia.processing = false;
        inertia.can = {};
        inertia.platformAdmin = false;
    });

    it('tells an empty list apart from a search that found nobody', async () => {
        const empty = await render(IndexPage, emptyList);
        const unmatched = await render(IndexPage, { ...emptyList, filters: { ...emptyList.filters, q: 'x' } });

        expect(empty.text).toContain('Belum ada karyawan');
        expect(unmatched.text).toContain('Tidak ada karyawan yang cocok');
    });

    it('offers only what the person may do', async () => {
        const reader = await render(IndexPage, emptyList);
        inertia.can = { 'employees.import': true, 'employees.export': true };
        const hr = await render(IndexPage, { ...emptyList, can: everything });

        for (const offer of ['Tambah karyawan', 'Impor', 'Ekspor', 'Beri akses ke semua yang belum']) {
            expect(reader.text).not.toContain(offer);
            expect(hr.text).toContain(offer);
        }
    });

    it('warns about access that is still to be taken away, and says why an action failed', async () => {
        inertia.errors = { access: 'Sesi Anda sudah berakhir.' };
        const page = await render(IndexPage, {
            ...emptyList,
            unrevoked: [{ email: 'lama@example.test', message: 'Belum berhasil dicabut.' }],
        });

        expect(page.text).toContain('Akses karyawan yang sudah dihapus belum dicabut');
        expect(page.text).toContain('lama@example.test');
        expect(page.text).toContain('Sesi Anda sudah berakhir.');
    });

    it('shows a record with what is missing named, and no action without permission', async () => {
        const page = await render(ShowPage, record);

        expect(page.text).toContain('Belum diisi');
        expect(page.text).toContain('Belum tertaut ke akun.');
        expect(page.text).toContain('Akses masuk');
        expect(page.text).not.toContain('Akses login');
        for (const offer of ['Hapus', 'Ubah', 'Beri akses', 'Lepas akun', 'Tautkan']) {
            expect(page.text).not.toContain(offer);
        }
    });

    it('says when there is no account that could be linked', async () => {
        const page = await render(ShowPage, { ...record, candidates: [], can: everything });

        expect(page.text).toContain('belum ada akun yang bisa ditautkan');
    });

    it('marks what is wrong on the form and points screen readers at why', async () => {
        inertia.errors = { email: 'Email sudah dipakai karyawan lain.' };
        const page = await render(FormPage, {
            tenant: 'tenant-1',
            employee: null,
            statuses,
            genders: [],
            structure: noStructure,
        });

        expect(page.text).toContain('Data belum disimpan');
        expect(page.text).toContain('Email sudah dipakai karyawan lain.');
        expect(page.html).toMatch(/<input[^>]*name="email"[^>]*aria-invalid="true"/);
        expect(page.html).toMatch(/<input[^>]*name="email"[^>]*aria-describedby="[^"]+"/);
    });

    it('cannot be sent twice while it is saving', async () => {
        inertia.processing = true;
        const page = await render(FormPage, {
            tenant: 'tenant-1',
            employee,
            statuses,
            genders: [],
            structure: noStructure,
        });

        expect(page.text).toContain('Menyimpan…');
        expect(page.html).toMatch(/<button(?=[^>]*type="submit")(?=[^>]*disabled)[^>]*>/);
    });

    it('shows the numbers as the server masked them, with the way to the full ones for those granted', async () => {
        const masked = { ...noIdentity, nik: '3201********0004' };
        const reader = await render(ShowPage, { ...record, identity: masked });
        const granted = await render(ShowPage, { ...record, identity: masked, can: everything });

        expect(reader.text).toContain('3201********0004');
        expect(reader.html).not.toContain('/employees/1/identity/edit');
        expect(granted.html).toContain('href="/employees/1/identity/edit"');
    });

    it('says why numbers were refused, and cannot be sent twice', async () => {
        inertia.errors = { nik: 'NIK sudah dipakai karyawan lain.' };
        inertia.processing = true;
        const page = await render(IdentityPage, identityForm);

        expect(page.text).toContain('NIK sudah dipakai karyawan lain.');
        expect(page.html).toMatch(/<input[^>]*name="nik"[^>]*aria-invalid="true"/);
        expect(page.html).toMatch(/<input[^>]*value="3201123456780004"/);
        expect(page.html).toMatch(/<button(?=[^>]*type="submit")(?=[^>]*disabled)[^>]*>/);
    });

    it('lists the problems of a refused file', async () => {
        const page = await render(ImportPage, {
            tenant: 'tenant-1',
            columns: ['employee_number', 'full_name'],
            max_rows: 5000,
            max_bytes: 5242880,
            row_errors: [{ row: 2, column: 'full_name', message: 'Nama lengkap wajib diisi.' }],
            total_errors: 1,
            runs: [],
        });

        expect(page.text).toContain('Nama lengkap wajib diisi.');
        expect(page.text).toContain('Berkas karyawan');
        expect(page.text).not.toContain('File karyawan');
        expect(page.text).toContain('5.000');
    });

    it('tells someone without a record that they have none', async () => {
        const page = await render(ProfilePage, {
            tenant: 'tenant-1',
            employee: null,
            can_update: false,
            assets: [],
            documents: [],
        });

        expect(page.text.toLowerCase()).toContain('belum');
        expect(page.html).toContain('href="/dashboard"');
        expect(page.html).not.toContain('href="/employees/create"');

        inertia.can = { 'employees.create': true };
        const hr = await render(ProfilePage, {
            tenant: 'tenant-1',
            employee: null,
            can_update: false,
            assets: [],
            documents: [],
        });

        expect(hr.html).toContain('href="/employees/create"');
    });

    it('cannot take access away twice while the platform is being asked', async () => {
        inertia.processing = true;
        const page = await render(IndexPage, {
            ...emptyList,
            unrevoked: [{ email: 'lama@example.test', message: null }],
            can: everything,
        });

        expect(page.html).toMatch(/<button(?=[^>]*disabled)[^>]*>\s*(<!--.*?-->)*\s*Cabut lagi/);
    });

    it('cannot invite twice while an invitation is going out, and says why linking failed', async () => {
        inertia.processing = true;
        inertia.errors = { user_id: 'Akun itu sudah tertaut ke karyawan lain.' };
        const page = await render(ShowPage, { ...record, candidates: [], can: everything });

        expect(page.html).toMatch(/<button(?=[^>]*disabled)[^>]*>(?:(?!<\/button>)[\s\S])*Beri akses/);
        expect(page.text).toContain('Akun itu sudah tertaut ke karyawan lain.');
    });

    it('cannot send a file or a contact change twice', async () => {
        inertia.processing = true;
        const upload = await render(ImportPage, {
            tenant: 'tenant-1',
            columns: ['employee_number'],
            max_rows: 5000,
            max_bytes: 5242880,
            row_errors: [],
            total_errors: 0,
            runs: [],
        });
        const profile = await render(ProfilePage, {
            tenant: 'tenant-1',
            employee,
            can_update: true,
            assets: [],
            documents: [],
        });

        expect(upload.text).toContain('Mengimpor…');
        expect(profile.text).toContain('Menyimpan…');
        for (const page of [upload, profile]) {
            expect(page.html).toMatch(/<button(?=[^>]*type="submit")(?=[^>]*disabled)[^>]*>/);
        }
    });

    it('says when nobody has come into the tenant yet', async () => {
        const people = { data: [], from: null, to: null, total: 0, current_page: 1, last_page: 1 };
        const page = await render(PeoplePage, { tenant: 'tenant-1', people, roles: [], permissions: [] });

        expect(page.text).toContain('Belum ada orang yang masuk');
    });

    it('keeps who manages permissions from everyone but a platform admin', async () => {
        const props = {
            tenant: 'tenant-1',
            person: { id: 2, name: 'Sari Dewi', email: 'sari@example.test' },
            roles: [],
            permissions: [],
            available_roles: [],
            available_permissions: ['permissions.manage'],
        };
        const granted = await render(PersonPage, props);
        inertia.platformAdmin = true;
        const admin = await render(PersonPage, props);

        expect(granted.text).toContain('Hanya admin platform');
        expect(granted.html).toMatch(/<button(?=[^>]*role="checkbox")(?=[^>]*disabled)[^>]*>/);
        expect(admin.text).not.toContain('Hanya admin platform');
    });

    it('says why a change of access was refused, and cannot be sent twice', async () => {
        inertia.errors = { roles: 'Peran tidak dikenal.' };
        inertia.processing = true;
        const page = await render(PersonPage, {
            tenant: 'tenant-1',
            person: { id: 2, name: 'Sari Dewi', email: 'sari@example.test' },
            roles: [],
            permissions: [],
            available_roles: [],
            available_permissions: [],
        });

        expect(page.text).toContain('Akses belum disimpan');
        expect(page.text).toContain('Peran tidak dikenal.');
        expect(page.html).toMatch(/<button(?=[^>]*type="submit")(?=[^>]*disabled)[^>]*>/);
    });

    it('says how someone is employed, until when, and what is still to come', async () => {
        const page = await render(ShowPage, { ...record, employment });

        expect(page.text).toContain('Kontrak (PKWT)');
        expect(page.text).toContain('31 Maret 2027');
        expect(page.text).toContain('menunggu tanggal berlaku');
        expect(page.text).toContain('Jabatan: Manajer');
        expect(page.text).toContain('Diangkat tetap');
        for (const offer of ['Catat perubahan', 'Batalkan']) {
            expect(page.text).not.toContain(offer);
        }
    });

    it('offers recording and calling off only to who may change records', async () => {
        const page = await render(ShowPage, { ...record, employment, can: everything });

        expect(page.text).toContain('Catat perubahan');
        // Only the change still waiting can be called off.
        expect(page.text.match(/Batalkan/g)).toHaveLength(1);
    });

    it('says when no employment was ever recorded', async () => {
        const page = await render(ShowPage, record);

        expect(page.text).toContain('Belum ada catatan hubungan kerja');
    });

    it('lists what someone holds and what came back', async () => {
        const page = await render(ShowPage, { ...record, assets });

        expect(page.text).toContain('ThinkPad T14');
        expect(page.text).toContain('SN-1');
        expect(page.text).toContain('Diserahkan 1 April 2026');
        expect(page.text).toContain('Dikembalikan 2 Mei 2026');
        for (const offer of ['Serahkan aset', 'Catat pengembalian']) {
            expect(page.text).not.toContain(offer);
        }
    });

    it('offers handing over and taking back only to who may change records', async () => {
        const page = await render(ShowPage, { ...record, assets, can: everything });

        expect(page.text).toContain('Serahkan aset');
        // Only what is still held can be taken back.
        expect(page.text.match(/Catat pengembalian/g)).toHaveLength(1);
    });

    it('warns when someone who left still holds something', async () => {
        const left = { ...record, employee: { ...employee, status: 'terminated' }, assets };
        const page = await render(ShowPage, left);
        const active = await render(ShowPage, { ...record, assets });

        expect(page.text).toContain('1 aset belum dikembalikan');
        expect(active.text).not.toContain('belum dikembalikan');
    });

    it('shows a person what they hold on their own profile', async () => {
        const page = await render(ProfilePage, {
            tenant: 'tenant-1',
            employee,
            can_update: false,
            assets,
            documents: [],
        });

        expect(page.text).toContain('Aset dari perusahaan');
        expect(page.text).toContain('ThinkPad T14');
        expect(page.text).not.toContain('Catat pengembalian');
    });

    it('lists the papers without handing them to who may not read them', async () => {
        const page = await render(ShowPage, { ...record, documents });

        expect(page.text).toContain('KTP Sari.pdf');
        expect(page.text).toContain('Berlaku sampai 15 Januari 2027');
        expect(page.html).not.toContain('/documents/');
        expect(page.text).not.toContain('Unggah dokumen');
    });

    it('offers reading, adding and removing papers to who may see sensitive data', async () => {
        const page = await render(ShowPage, { ...record, documents, can: everything });

        expect(page.html).toContain('href="/employees/1/documents/5"');
        expect(page.text).toContain('Unggah dokumen');
        expect(page.html).toContain('aria-label="Hapus KTP Sari.pdf"');
    });

    it('says when there are no papers', async () => {
        const page = await render(ShowPage, record);

        expect(page.text).toContain('Belum ada dokumen');
    });

    it('lets a person download their own papers', async () => {
        const own = { tenant: 'tenant-1', employee, can_update: false, assets: [] };
        const page = await render(ProfilePage, { ...own, documents });

        expect(page.html).toContain('href="/profile/documents/5"');
        expect(page.text).toContain('Unduh');
        expect(page.text).not.toContain('Unggah dokumen');
    });

    const emptyReport = {
        tenant: 'tenant-1',
        contracts: [],
        missing_documents: [],
        unreturned: [],
        can: { export_identities: false },
    };
    const person = { employee_id: 1, employee_number: 'E-001', full_name: 'Sari Dewi' };

    it('names what needs attention and links to each record', async () => {
        const page = await render(ReportPage, {
            ...emptyReport,
            contracts: [
                { ...person, ends: '2027-01-15', days_left: 20 },
                { ...person, employee_id: 2, ends: '2026-12-01', days_left: -3 },
            ],
            missing_documents: [{ ...person, missing: ['ktp', 'contract'] }],
            unreturned: [{ ...person, assets: ['ThinkPad T14'] }],
        });

        expect(page.text).toContain('20 hari lagi');
        expect(page.text).toContain('Lewat 3 hari');
        expect(page.text).toContain('KTP, Kontrak kerja');
        expect(page.text).toContain('ThinkPad T14');
        expect(page.html).toContain('href="/employees/1"');
    });

    it('says when nothing needs attention, and keeps the identity file from who may not take it', async () => {
        const page = await render(ReportPage, emptyReport);

        expect(page.text).toContain('Tidak ada kontrak yang perlu ditindaklanjuti');
        expect(page.text).toContain('Berkas karyawan aktif sudah lengkap');
        expect(page.text).toContain('Tidak ada aset yang tertinggal');
        expect(page.text).not.toContain('Data identitas');
    });

    const exports = { requests: [], other_approvers: 1 };
    const asked = {
        id: 3,
        purpose: 'Pelaporan BPJS tahunan',
        format: 'xlsx',
        status: null,
        state: 'pending',
        requested_by: 'Sari Wijaya',
        decided_by: null,
        created_at: '2026-12-02T03:00:00Z',
        expires_at: null,
        mine: false,
    };

    function reports(identity_exports: Record<string, unknown>) {
        return render(ReportPage, { ...emptyReport, can: { export_identities: true }, identity_exports });
    }

    it('asks what the identity file is for before it can be asked for', async () => {
        inertia.errors = { purpose: 'Tulis keperluan paling sedikit 10 karakter.' };
        const page = await reports(exports);

        expect(page.html).toMatch(/<textarea(?=[^>]*required)(?=[^>]*minlength="10")[^>]*>/);
        expect(page.text).toContain('Ajukan ekspor');
        expect(page.text).not.toContain('export');
        expect(page.text).toContain('Tulis keperluan paling sedikit 10 karakter.');
    });

    it('lets someone else decide a request, not the one who asked', async () => {
        const others = await reports({ ...exports, requests: [asked] });
        const own = await reports({ ...exports, requests: [{ ...asked, mine: true }] });

        expect(others.text).toContain('Pelaporan BPJS tahunan');
        expect(others.text).toContain('Setujui');
        expect(others.text).toContain('Tolak');
        expect(own.text).toContain('Menunggu persetujuan');
        expect(own.text).not.toContain('Setujui');
    });

    it('hands an approved file to the one who asked, until it lapses', async () => {
        const approved = {
            ...asked,
            mine: true,
            state: 'approved',
            decided_by: 'Budi',
            expires_at: '2026-12-03T03:00:00Z',
        };
        const ready = await reports({ ...exports, requests: [approved] });
        const lapsed = await reports({ ...exports, requests: [{ ...approved, state: 'expired' }] });

        expect(ready.html).toContain('href="/identity-export-requests/3/file"');
        expect(ready.text).toContain('Unduh berkas');
        expect(lapsed.html).not.toContain('/identity-export-requests/3/file');
        expect(lapsed.text).toContain('Kedaluwarsa');
    });

    it('warns when there is nobody else to approve', async () => {
        const { text } = await reports({ ...exports, other_approvers: 0 });

        expect(text).toContain('Belum ada orang lain yang bisa menyetujui');
    });
});

/** Every module says what it is for and how to use it, so nobody has to be taught. */
const noEntries = { data: [], prev_page_url: null, next_page_url: null, total: 0, from: null, to: null };
const agreeing = { duplicates: [], unlinked: [], stale_documents: [], unsigned: [] };

const draftLetter = {
    id: 8,
    title: 'Perjanjian kerja',
    kind: 'contract',
    state: 'draft',
    letter: 'Kami mengangkat Sari Dewi.',
    hr_name: null,
    hr_signed_at: null,
    signer_name: null,
    signed_at: null,
    declined_at: null,
    decline_reason: null,
    document_id: null,
    created_at: '2026-12-02T03:00:00Z',
};
const sentLetter = { ...draftLetter, state: 'viewed', hr_name: 'Budi', hr_signed_at: '2026-12-02T03:00:00Z' };
const signedLetter = {
    ...sentLetter,
    state: 'signed',
    signer_name: 'Sari Dewi',
    signed_at: '2026-12-03T03:00:00Z',
    document_id: 9,
};
const template = { id: 3, name: 'Perjanjian PKWT', kind: 'contract', body: 'Kami mengangkat {{full_name}}.' };

describe('change history', () => {
    it('dates when a change was recorded by the company day, not the UTC one', async () => {
        // 06.30 on the 15th in Jakarta.
        const entry = {
            id: 1,
            effective_date: '2026-12-01',
            reason: 'Promosi',
            source: 'form',
            actor: 'Sari',
            created_at: '2026-12-14T23:30:00Z',
            changes: [],
        };

        const { text } = await render(HistoryCard, { entries: [entry] });

        expect(text).toContain('dicatat 15 Desember 2026');
    });
});

describe('letters to sign', () => {
    beforeEach(() => {
        inertia.errors = {};
        inertia.processing = false;
        inertia.can = {};
    });

    const profile = { tenant: 't', employee, can_update: false, assets: [], documents: [] };

    it('keeps letters from a record whose reader may not see sensitive data', async () => {
        const { text } = await render(ShowPage, record);

        expect(text).not.toContain('Tanda tangan dokumen');
    });

    it('says that signing here is a simulation, and offers to draft, send and discard', async () => {
        const { text } = await render(ShowPage, {
            ...record,
            can: everything,
            signatures: { requests: [draftLetter], templates: [template] },
        });

        for (const shown of [
            'Tanda tangan dokumen',
            'Simulasi',
            'Draf',
            'Buat draf',
            'Tandatangani &amp; kirim',
            'Buang draf',
        ]) {
            expect(text).toContain(shown);
        }
    });

    it('offers nothing more on a letter that was sent, and the signed copy on a signed one', async () => {
        const sent = await render(ShowPage, {
            ...record,
            can: everything,
            signatures: { requests: [sentLetter], templates: [template] },
        });
        const signed = await render(ShowPage, {
            ...record,
            can: everything,
            signatures: { requests: [signedLetter], templates: [template] },
        });

        expect(sent.text).toContain('Dibaca');
        expect(sent.text).not.toContain('Buang draf');
        expect(signed.html).toContain('href="/employees/1/documents/9"');
    });

    it('points to the templates when there is none to draft from', async () => {
        const { text, html } = await render(ShowPage, {
            ...record,
            can: everything,
            signatures: { requests: [], templates: [] },
        });

        expect(html).toContain('href="/document-templates"');
        expect(text).not.toContain('Buat draf');
    });

    it('lists on the profile what waits for the person', async () => {
        const { html, text } = await render(ProfilePage, { ...profile, signatures: [sentLetter] });

        expect(text).toContain('Dokumen untuk ditandatangani');
        expect(html).toContain('href="/profile/signature-requests/8"');
    });

    it('asks for consent before a signature, and takes a refusal with its reason', async () => {
        inertia.errors = { agreed: 'Centang bahwa Anda sudah membaca dan menyetujui dokumen ini.' };
        const { html, text } = await render(LetterPage, { tenant: 't', request: sentLetter });

        expect(text).toContain('Kami mengangkat Sari Dewi.');
        expect(text).toContain('Simulasi');
        expect(text).toContain('Centang bahwa Anda sudah membaca');
        expect(html).toMatch(/<button(?=[^>]*role="checkbox")[^>]*>/);
        expect(text).toContain('Tanda tangani');
        expect(text).toContain('Tolak');
    });

    it('asks nothing more of a signed letter, and hands over the copy', async () => {
        const { html, text } = await render(LetterPage, { tenant: 't', request: signedLetter });

        expect(html).toContain('href="/profile/documents/9"');
        expect(text).not.toContain('Tanda tangani');
        expect(html).not.toContain('role="checkbox"');
    });

    it('says why a letter was refused, and cannot be signed or drafted twice', async () => {
        inertia.errors = { state: 'Dokumen ini sudah tidak menunggu tanda tangan.' };
        inertia.processing = true;
        const letter = await render(LetterPage, { tenant: 't', request: sentLetter });
        const card = await render(ShowPage, {
            ...record,
            can: everything,
            signatures: { requests: [], templates: [template] },
        });

        expect(letter.text).toContain('sudah tidak menunggu tanda tangan');
        expect(letter.text).toContain('Menandatangani…');
        expect(card.text).toContain('sudah tidak menunggu tanda tangan');
        expect(card.text).toContain('Menyiapkan…');
    });

    it('says when there is no template yet', async () => {
        const { text } = await render(TemplatesPage, { tenant: 't', templates: [], placeholders: ['full_name'] });

        expect(text).toContain('Belum ada templat');
    });

    it('lists each template with what it fills in, and offers to change it', async () => {
        const { text, html } = await render(TemplatesPage, {
            tenant: 't',
            templates: [template],
            placeholders: ['full_name', 'nik'],
        });

        expect(text).toContain('Perjanjian PKWT');
        expect(text).toContain('Kontrak kerja');
        expect(text).toContain('{{nik}}');
        expect(html).toContain('aria-label="Ubah Perjanjian PKWT"');
        expect(html).toContain('aria-label="Hapus Perjanjian PKWT"');
    });
});

describe('how to use each page', () => {
    const list = { data: [], links: [], total: 0, from: null, to: null, last_page: 1 };
    const person = { id: 2, name: 'Budi', email: 'budi@example.test' };
    const importProps = {
        tenant: 't',
        columns: ['employee_number'],
        max_rows: 5000,
        max_bytes: 5242880,
        row_errors: [],
        total_errors: 0,
        runs: [],
    };

    const pages: [string, Component, Record<string, unknown>][] = [
        ['the employee list', IndexPage, emptyList],
        ['the form', FormPage, { tenant: 't', employee: null, statuses: [], genders: [], structure: noStructure }],
        ['a record', ShowPage, record],
        ['the identity numbers', IdentityPage, { tenant: 't', employee, identity: noIdentity, ptkp_statuses: [] }],
        [
            'the reports',
            ReportPage,
            { tenant: 't', contracts: [], missing_documents: [], unreturned: [], can: { export_identities: false } },
        ],
        ['the people', PeoplePage, { tenant: 't', people: { ...list, data: [] }, roles: [], permissions: [] }],
        [
            'one person’s access',
            PersonPage,
            { tenant: 't', person, roles: [], permissions: [], available_roles: [], available_permissions: [] },
        ],
        ['the import', ImportPage, importProps],
        ['the access log', AccessLogPage, { tenant: 't', entries: noEntries }],
        [
            'the reconciliation',
            ReconciliationPage,
            { tenant: 't', checks: agreeing, issues: [], owners: [], can: { update: true } },
        ],
        [
            'the profile',
            ProfilePage,
            { tenant: 't', employee, can_update: true, assets: [], documents: [], signatures: [] },
        ],
        ['the letter templates', TemplatesPage, { tenant: 't', templates: [], placeholders: ['full_name'] }],
        ['a letter to sign', LetterPage, { tenant: 't', request: sentLetter }],
    ];

    it.each(pages)('guides the reader on %s', async (_, page, props) => {
        const { text } = await render(page, props);

        expect(text).toContain('Cara menggunakan halaman ini');
    });
});

describe('the history of a record and the inventory', () => {
    const entry = {
        id: 1,
        changes: [{ field: 'position', before: 'Staf', after: 'Supervisor' }],
        reason: 'Promosi',
        effective_date: '2026-12-01',
        source: 'form',
        actor: 'Budi',
        created_at: '2026-12-02T03:00:00Z',
    };
    const laptop = {
        id: 1,
        code: 'LPT-07',
        kind: 'laptop',
        name: 'MacBook Air',
        serial: 'MB-1',
        status: 'assigned',
        holder: { id: 1, full_name: 'Sari Dewi' },
    };

    it('says what changed, from when and why', async () => {
        const { text } = await render(ShowPage, { ...record, history: [entry] });

        expect(text).toContain('Riwayat perubahan');
        expect(text).toContain('Promosi');
        expect(text).toContain('Jabatan: Staf → Supervisor');
    });

    it('asks a new record how the person is employed, and a changed one why', async () => {
        const form = { tenant: 'tenant-1', statuses, genders: [], structure: noStructure };
        const added = await render(FormPage, { ...form, employee: null });
        const changed = await render(FormPage, { ...form, employee });

        expect(added.text).toContain('Jenis hubungan kerja');
        expect(added.text).not.toContain('Alasan perubahan');
        expect(changed.text).toContain('Alasan perubahan');
        expect(changed.text).toContain('Berlaku mulai');
    });

    it('offers the names a company keeps and locks what only a work change may move', async () => {
        const structure = { departments: ['Keuangan'], positions: [] };
        const form = { tenant: 'tenant-1', statuses, genders: [], structure };
        const added = await render(FormPage, { ...form, employee: null });
        const changed = await render(FormPage, { ...form, employee: { ...employee, department: 'Gudang' } });
        const left = await render(FormPage, { ...form, employee: { ...employee, status: 'resigned' } });

        // A list to choose from for what is kept, free text for what is not.
        expect(added.html).not.toMatch(/<input[^>]*name="department"/);
        expect(added.html).toMatch(/<button(?=[^>]*id="department")(?![^>]*\sdisabled(?=[\s=>/]))[^>]*>/);
        expect(added.html).toMatch(/<input[^>]*name="position"/);
        expect(added.text).toContain('Mengundurkan diri');

        // A name that is filled stays as it is, even one that is no longer in the list.
        expect(changed.html).toMatch(/<button(?=[^>]*id="department")(?=[^>]*\sdisabled(?=[\s=>/]))[^>]*>/);
        expect(changed.text).toContain('Gudang');
        expect(changed.text).toContain('Diubah lewat perubahan kerja');
        expect(changed.text).not.toContain('Mengundurkan diri');
        expect(left.text).toContain('Mengundurkan diri');
    });

    it('lists what is left for someone who left, and offers ticks only to those who may', async () => {
        const line = (key: string, manual: boolean, done: boolean, remaining: number | null = null) => ({
            key,
            manual,
            done,
            remaining,
            ticked_by: manual && done ? 'Budi' : null,
            ticked_at: manual && done ? '2026-12-14T02:00:00Z' : null,
        });
        const offboarding = [
            line('assets', false, false, 2),
            line('access', false, true),
            line('reports', false, false, 1),
            line('payroll', true, true),
            line('handover', true, false),
            line('retention', true, false),
        ];
        const here = await render(ShowPage, record);
        const reader = await render(ShowPage, { ...record, offboarding });
        const clerk = await render(ShowPage, { ...record, offboarding, can: everything });

        expect(here.text).not.toContain('Penyelesaian keluar');
        for (const shown of [
            'Penyelesaian keluar',
            '2 dari 6 selesai',
            '2 aset belum kembali',
            '1 orang masih melapor kepadanya',
            'Gaji terakhir',
            'Ditandai Budi',
        ]) {
            expect(reader.text).toContain(shown);
        }
        expect(reader.text).not.toContain('Tandai selesai');
        expect(clerk.text).toContain('Tandai selesai');
        expect(clerk.text).toContain('Batalkan tanda');
    });

    it('says who is responsible for an ending contract, what was decided, and who may decide', async () => {
        const ending = {
            employee_id: 1,
            employee_number: 'E-001',
            full_name: 'Sari Dewi',
            ends: '2027-01-10',
            days_left: 27,
            manager: 'Bela Putri',
            decision: null,
        };
        const report = {
            tenant: 'tenant-1',
            missing_documents: [],
            unreturned: [],
            can: { export_identities: false, update: true },
        };
        const open = await render(ReportPage, { ...report, contracts: [ending] });
        const reader = await render(ReportPage, {
            ...report,
            can: { export_identities: false, update: false },
            contracts: [{ ...ending, manager: null }],
        });
        const asked = await render(ReportPage, {
            ...report,
            contracts: [
                { ...ending, decision: { movement: 'renewal', approved: false, effective_date: '2027-01-11' } },
            ],
        });
        const decided = await render(ReportPage, {
            ...report,
            contracts: [{ ...ending, decision: { movement: 'renewal', approved: true, effective_date: '2027-01-11' } }],
        });

        expect(open.text).toContain('Penanggung jawab: Bela Putri');
        expect(open.text).toContain('Belum diputuskan');
        expect(open.html).toContain('href="/employees/1?movement=renewal#hubungan-kerja"');
        expect(open.html).toContain('href="/employees/1?movement=termination#hubungan-kerja"');
        expect(reader.text).toContain('Belum ada atasan');
        expect(reader.html).not.toContain('?movement=');
        expect(asked.text).toContain('Perpanjangan menunggu persetujuan');
        expect(asked.html).not.toContain('?movement=');
        expect(decided.text).toContain('Sudah diputuskan: Perpanjangan');
        expect(decided.html).not.toContain('?movement=');
    });

    it('shows who joined and who left each month', async () => {
        const report = {
            tenant: 'tenant-1',
            contracts: [],
            missing_documents: [],
            unreturned: [],
            can: { export_identities: false, update: false },
        };
        const month = { month: '2026-12', joined: 3, left: 1, headcount: 42, rate: 2.4 };

        const page = await render(ReportPage, { ...report, turnover: [month] });

        expect(page.text).toContain('Masuk dan keluar');
        expect(page.text).toContain('Desember 2026');
        expect(page.text).toContain('42');
        expect(page.text).toContain('2,4%');
    });

    it('says whether records of former employees are ever deleted', async () => {
        const report = {
            tenant: 'tenant-1',
            contracts: [],
            missing_documents: [],
            unreturned: [],
            can: { export_identities: false, update: false },
        };

        const off = await render(ReportPage, { ...report, retention: { years: null } });
        const on = await render(ReportPage, { ...report, retention: { years: 7 } });
        const others = await render(ReportPage, { ...report, retention: null });

        expect(off.text).toContain('Tidak ada yang dihapus');
        expect(on.text).toContain('Dihapus 7 tahun setelah berhenti');
        expect(on.text).toContain('Matikan');
        expect(others.text).not.toContain('Retensi data');
    });

    it('opens the work change form with what was chosen in the report', async () => {
        const closed = await render(ShowPage, { ...record, can: everything });
        inertia.url = '/employees/1?movement=termination';
        const chosen = await render(ShowPage, { ...record, can: everything });
        const reader = await render(ShowPage, record);
        inertia.url = '/';

        expect(closed.text).not.toContain('Ajukan perubahan');
        expect(chosen.text).toContain('Ajukan perubahan');
        expect(chosen.text).toContain('Pemberhentian (PHK)');
        expect(reader.text).not.toContain('Ajukan perubahan');
    });

    it('lists each asset with its code, state and holder', async () => {
        const { text } = await render(AssetsPage, { tenant: 'tenant-1', assets: [laptop], can: { update: true } });

        for (const shown of ['MacBook Air', 'LPT-07', 'Dipegang', 'Sari Dewi', 'Tambah aset']) {
            expect(text).toContain(shown);
        }
    });

    it('says an empty inventory is empty and offers nothing to someone who only looks', async () => {
        const { text } = await render(AssetsPage, { tenant: 'tenant-1', assets: [], can: { update: false } });

        expect(text).toContain('Belum ada aset');
        expect(text).not.toContain('Tambah aset');
    });
});

describe('what is checked after the fact', () => {
    const viewed = {
        id: 1,
        action: 'employee.identity_viewed',
        subject: 'E-001',
        actor: 'Budi Santoso',
        meta: {},
        created_at: '2026-12-02T03:00:00Z',
    };
    const issue = {
        id: 3,
        source: 'finance',
        employee_number: 'E-001',
        field: 'department',
        hrms_value: 'Keuangan',
        source_value: 'Pemasaran',
        owner_sub: null,
        owner: null,
        due_on: '2026-12-09',
        overdue: true,
    };
    const props = { tenant: 't', checks: agreeing, issues: [issue], owners: [], can: { update: true } };

    it('says who did what with which record', async () => {
        const { text } = await render(AccessLogPage, {
            tenant: 't',
            entries: { ...noEntries, data: [viewed], total: 1, from: 1, to: 1 },
        });

        for (const shown of ['Membuka nomor identitas', 'E-001', 'Budi Santoso']) {
            expect(text).toContain(shown);
        }
    });

    it('names a candidate by number, never by anything of the person', async () => {
        const cv = { ...viewed, id: 2, action: 'ats.candidate_cv_downloaded', subject: 'ats_candidate:7' };
        const { text } = await render(AccessLogPage, {
            tenant: 't',
            entries: { ...noEntries, data: [cv], total: 1, from: 1, to: 1 },
        });

        expect(text).toContain('Mengunduh CV kandidat');
        expect(text).toContain('Kandidat #7');
    });

    it('shows both sides of a difference and that it is late', async () => {
        const { text } = await render(ReconciliationPage, props);

        for (const shown of ['E-001', 'Departemen', 'Keuangan', 'Pemasaran', 'Finance', 'Terlambat']) {
            expect(text).toContain(shown);
        }
        expect(text).toContain('Bandingkan');
    });

    it('offers no upload and no settling to someone who only looks', async () => {
        const { text } = await render(ReconciliationPage, { ...props, can: { update: false } });

        expect(text).not.toContain('Bandingkan');
        expect(text).not.toContain('Tandai selesai');
    });

    it('lists what the records disagree on among themselves', async () => {
        const sari = { employee_id: 1, employee_number: 'E-001', full_name: 'Sari Dewi' };
        const { text } = await render(ReconciliationPage, {
            ...props,
            issues: [],
            checks: {
                duplicates: [{ field: 'email', employees: [sari, { ...sari, employee_id: 2 }] }],
                unlinked: [sari],
                stale_documents: [{ ...sari, kind: 'kitas', name: 'kitas.pdf', expired_on: '2026-11-30' }],
                unsigned: [
                    {
                        employee: sari,
                        title: 'Perjanjian kerja',
                        state: 'declined',
                        reason: 'Gaji belum sesuai',
                        sent_at: '2026-12-01T03:00:00Z',
                    },
                ],
            },
        });

        for (const shown of [
            'Email sama',
            'Belum punya akun',
            'KITAS',
            'Tidak ada selisih',
            'Perjanjian kerja',
            'Gaji belum sesuai',
        ]) {
            expect(text).toContain(shown);
        }
    });

    it('remembers each import and what was wrong with it', async () => {
        const { text } = await render(ImportPage, {
            tenant: 't',
            columns: ['employee_number'],
            max_rows: 5000,
            max_bytes: 5242880,
            row_errors: [],
            total_errors: 0,
            runs: [
                {
                    id: 1,
                    file_name: 'salah.csv',
                    outcome: 'rejected',
                    created: 0,
                    updated: 0,
                    errors: [{ row: 2, column: 'full_name', message: 'Nama wajib diisi.' }],
                    error_count: 1,
                    actor: 'Budi',
                    created_at: '2026-12-02T03:00:00Z',
                },
            ],
        });

        for (const shown of ['Riwayat impor', 'salah.csv', 'Ditolak', 'Budi']) {
            expect(text).toContain(shown);
        }
    });
});

describe('what an export holds', () => {
    it('asks which columns and what for, and sends both', async () => {
        const { html, text } = await render(ExportForm, { filters: { department: 'HR' }, filtered: true });

        expect(html).toContain('action="/employee-exports"');
        expect(html).toContain('method="get"');
        expect(html).toMatch(/<input(?=[^>]*name="department")(?=[^>]*value="HR")[^>]*>/);
        expect(html).toMatch(/<input(?=[^>]*name="columns")(?=[^>]*value="employee_number,full_name,)[^>]*>/);
        expect(html).toMatch(/<textarea(?=[^>]*name="purpose")(?=[^>]*required)[^>]*>/);
        for (const shown of ['Nomor karyawan', 'Akhir kontrak', 'Unduh berkas']) {
            expect(text).toContain(shown);
        }
    });
});

describe('approvals page', () => {
    const none = { tenant: 't', changes: [], lines: [], decided: [], people: [] };
    const asked = {
        employee_id: 1,
        mine: false,
        route: { steps: [], problems: ['no_manager'] },
        change: {
            ...agreement,
            id: 9,
            movement: 'promotion',
            employment_type: 'permanent',
            position: 'Manajer',
            effective_date: '2027-01-15',
            reason: 'Promosi tahunan',
            affects_salary: true,
            prorate: true,
            state: 'proposed',
        },
    };
    const people = [{ id: 1, number: 'E-1', name: 'Andi' }];

    beforeEach(() => {
        inertia.errors = {};
        inertia.processing = false;
    });

    it('says when nothing waits', async () => {
        expect((await render(ApprovalsPage, none)).text).toContain('Tidak ada yang menunggu keputusan');
    });

    it('shows what is asked, what payroll has to do and offers the decision', async () => {
        const { text } = await render(ApprovalsPage, { ...none, changes: [asked], people });

        expect(text).toContain('Andi');
        expect(text).toContain('Promosi');
        expect(text).toContain('Jabatan: Manajer');
        expect(text).toContain('dihitung prorata');
        expect(text).toContain('Belum punya atasan');
        expect(text).toContain('Setujui');
    });

    it('tells the one who decides that the person never came to work', async () => {
        const left = { ...asked, change: { ...asked.change, movement: 'termination', never_started: true } };
        const { text } = await render(ApprovalsPage, { ...none, changes: [left], people });

        expect(text).toContain('Tidak pernah masuk kerja');
    });

    it('offers no decision on one’s own request', async () => {
        const { text } = await render(ApprovalsPage, {
            ...none,
            changes: [{ ...asked, mine: true }],
            people,
        });

        expect(text).toContain('Ini pengajuan Anda');
        expect(text).not.toContain('Catatan keputusan (opsional)');
    });
});

describe('employment changes', () => {
    const props = {
        tenant: 'tenant-1',
        employeeId: 1,
        employment: {
            current: null,
            history: [
                {
                    id: 7,
                    state: 'proposed',
                    movement: 'renewal',
                    employment_type: 'contract',
                    effective_date: '2027-01-01',
                    contract_end: '2027-12-31',
                    reason: 'Perpanjangan',
                },
            ],
        },
        documents: [],
        choices: { departments: [], positions: [], branches: [], people: [] },
        canUpdate: true,
    };

    afterEach(() => {
        calling.off = null;
        inertia.url = '/';
        inertia.errors = {};
        inertia.processing = false;
    });

    it('shows the form for a change sending and what it was refused for', async () => {
        inertia.url = '/employees/1?movement=renewal';
        inertia.processing = true;
        inertia.errors = { contract_end: 'Isi akhir kontrak untuk jenis ini.' };

        const { text } = await render(EmploymentCard, props);

        expect(text).toContain('Mengirim…');
        expect(text).toContain('Isi akhir kontrak untuk jenis ini.');
    });

    it('asks whether someone never came only when the change ends the employment', async () => {
        inertia.url = '/employees/1?movement=termination';
        const leaving = await render(EmploymentCard, props);

        expect(leaving.text).toContain('Tidak pernah masuk kerja');
        expect(leaving.text).toContain('kursi lowongan');

        inertia.url = '/employees/1?movement=resignation';
        expect((await render(EmploymentCard, props)).text).toContain('Tidak pernah masuk kerja');

        inertia.url = '/employees/1?movement=renewal';
        expect((await render(EmploymentCard, props)).text).not.toContain('Tidak pernah masuk kerja');
    });

    it('says in the history which ending was marked as never started', async () => {
        const ended = { ...props.employment.history[0], id: 8, movement: 'termination', never_started: true };
        const { text } = await render(EmploymentCard, { ...props, employment: { current: null, history: [ended] } });

        expect(text).toContain('Tidak pernah masuk kerja');
    });

    it('shows calling a change off as under way and why it was refused', async () => {
        calling.off = 7;
        inertia.processing = true;
        inertia.errors = { reason: 'Tulis alasan pembatalan.' };

        const { text } = await render(EmploymentCard, props);

        expect(text).toContain('Alasan pembatalan');
        expect(text).toContain('Tulis alasan pembatalan.');
        expect(text).toContain('Membatalkan…');
    });
});

describe('asking to change personal data', () => {
    const profile = {
        tenant: 'tenant-1',
        employee,
        can_update: true,
        assets: [],
        documents: [],
        identity: { ...noIdentity, nik: '••••••••••••0004' },
        changes: [],
    };
    const waiting = {
        id: 7,
        fields: ['bank_account'],
        values: [{ field: 'bank_account', value: '••••5678', current: null }],
        status: 'pending',
        note: null,
        created_at: '2026-12-15T02:00:00Z',
        decided_at: null,
    };

    it('shows the masked numbers and offers a request', async () => {
        const page = await render(ProfilePage, profile);

        expect(page.text).toContain('Data pribadi dan rekening');
        expect(page.text).toContain('••••••••••••0004');
        expect(page.text).toContain('Ajukan perubahan');
    });

    it('lets one request wait at a time, which its owner may take back', async () => {
        const page = await render(ProfilePage, { ...profile, changes: [waiting] });

        expect(page.text).toContain('Menunggu HR');
        expect(page.text).toContain('Batalkan pengajuan');
        expect(page.text).not.toContain('Ajukan perubahan');
    });

    it('says why a request was turned down', async () => {
        const page = await render(ProfilePage, {
            ...profile,
            changes: [{ ...waiting, status: 'rejected', note: 'Bukti tidak terbaca' }],
        });

        expect(page.text).toContain('Ditolak');
        expect(page.text).toContain('Bukti tidak terbaca');
        expect(page.text).toContain('Ajukan perubahan');
    });

    it('asks for proof once, and shows what the server refused', async () => {
        inertia.errors = { proof: 'Lampirkan bukti untuk perubahan ini.' };
        const page = await render(ChangeRequestForm, { tenant: 'tenant-1' });

        expect(page.text).toContain('Bukti');
        expect(page.text).toContain('Lampirkan bukti untuk perubahan ini.');
        expect(page.text).toContain('Kirim ke HR');
    });

    it('lists what waits for HR without any of the numbers', async () => {
        const page = await render(ChangeQueuePage, {
            tenant: 'tenant-1',
            pending: [
                {
                    id: 7,
                    employee: 'Sari Dewi',
                    employee_number: 'E-001',
                    fields: ['nik', 'bank_account'],
                    has_evidence: true,
                    created_at: '2026-12-15T02:00:00Z',
                },
            ],
        });

        expect(page.text).toContain('Sari Dewi');
        expect(page.text).toContain('NIK, Nomor rekening');
        expect(page.html).toContain('href="/profile-changes/7"');

        const none = await render(ChangeQueuePage, { tenant: 'tenant-1', pending: [] });
        expect(none.text).toContain('Tidak ada yang menunggu');
    });

    const review = {
        id: 7,
        employee: 'Sari Dewi',
        employee_number: 'E-001',
        values: [{ field: 'gender', value: 'female', current: null }],
        status: 'pending',
        note: null,
        created_at: '2026-12-15T02:00:00Z',
        evidence_url: '/profile-changes/7/evidence',
        own: false,
    };

    it('puts what is asked next to what the record says, with the proof', async () => {
        const page = await render(ChangeReviewPage, { tenant: 'tenant-1', change: review });

        expect(page.text).toContain('Belum diisi');
        expect(page.text).toContain('Perempuan');
        expect(page.html).toContain('href="/profile-changes/7/evidence"');
        expect(page.text).toContain('Setujui');
        expect(page.text).toContain('Tolak');
    });

    it('offers no decision on one’s own request or a settled one', async () => {
        const own = await render(ChangeReviewPage, { tenant: 'tenant-1', change: { ...review, own: true } });
        expect(own.text).toContain('Ini pengajuan Anda');
        expect(own.text).not.toContain('Setujui');

        const done = await render(ChangeReviewPage, {
            tenant: 'tenant-1',
            change: { ...review, status: 'approved', evidence_url: null },
        });
        expect(done.text).toContain('Disetujui');
        expect(done.text).not.toContain('Tolak');
    });
});
