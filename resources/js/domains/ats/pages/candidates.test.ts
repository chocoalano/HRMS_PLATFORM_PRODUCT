/** What the candidate pages and their rules say, in each state a person can find them in. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { useCandidateList } from '../composables/useCandidates';
import {
    candidateStatusLabels,
    consentMethodChoices,
    consentState,
    importOutcomeLabels,
    matchLabels,
    sourceChoices,
    sourceLabels,
} from '../schemas/labels';
import {
    candidateDraft,
    candidateProblems,
    consentProblems,
    fileProblem,
    phoneShown,
    searchPayload,
} from '../schemas/candidate';
import type { CandidateDetail, CandidateRow, ImportPreview } from '../types/candidate';
import CandidatePage from './ats/Candidate.vue';
import CandidateImportPage from './ats/CandidateImport.vue';
import CandidatesPage from './ats/Candidates.vue';

const posted = vi.hoisted(() => vi.fn());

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
        router: { get: vi.fn(), post: posted, replace: vi.fn() },
        usePage: () => ({ flash: {}, props: {}, url: '/ats/candidates' }),
        useForm: (fields: object) =>
            reactive({
                ...fields,
                errors: {},
                processing: false,
                progress: null,
                transform: vi.fn(),
                clearErrors: vi.fn(),
                setError: vi.fn(),
                post: vi.fn(),
                put: vi.fn(),
                reset: vi.fn(),
            }),
    };
});

async function show(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, props) }));

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/[\s ]+/g, ' ');
}

const consent = { version: 'kandidat-v1', text: 'Saya menyetujui data saya dipakai untuk rekrutmen.' };

function row(over: Partial<CandidateRow> = {}): CandidateRow {
    return {
        id: 7,
        full_name: 'Siti Aminah',
        source: 'job_board',
        status: 'active',
        talent_pool: false,
        has_cv: true,
        consent_until: '2027-12-14',
        consent_covers: true,
        created_at: '2026-12-14T02:00:00Z',
        ...over,
    };
}

function detail(over: Partial<CandidateDetail> = {}): CandidateDetail {
    return {
        ...row(),
        email: 'siti@contoh.com',
        phone: '6281234567890',
        birth_date: '1998-05-04',
        source_note: 'Lowongan kasir',
        cv: null,
        shared_cv: null,
        consents: [],
        duplicates: [],
        ...over,
    };
}

function paged(data: CandidateRow[], total = data.length) {
    return { data, links: [], current_page: 1, last_page: 1, total, from: 1, to: data.length };
}

const listProps = {
    tenant: 't1',
    candidates: paged([]),
    filters: { source: null, status: null, talent_pool: null },
    search: null,
    today: '2026-12-14',
    consent,
};

describe('candidate labels', () => {
    it('name every source, status, way of consenting, match and import outcome', () => {
        expect(sourceChoices.map((one) => one.value)).toEqual([
            'referral',
            'job_board',
            'agency',
            'walk_in',
            'career_event',
            'internal',
            'other',
        ]);
        expect(sourceLabels.walk_in).toBe('Datang langsung');
        expect(Object.keys(candidateStatusLabels)).toHaveLength(5);
        expect(consentMethodChoices.map((one) => one.value)).toEqual(['written', 'email', 'verbal', 'uploaded_form']);
        expect(matchLabels.name_birth).toBe('Nama dan tanggal lahir sama');
        expect(importOutcomeLabels.duplicate).toBe('Duplikat');
    });

    it('says whether consent holds', () => {
        expect(consentState('2027-12-14', true)).toBe('Persetujuan berlaku sampai 14 Desember 2027');
        expect(consentState('2025-12-14', false)).toBe('Persetujuan kedaluwarsa 14 Desember 2025');
        expect(consentState(null, false)).toBe('Belum ada persetujuan');
    });
});

describe('candidate rules', () => {
    const today = '2026-12-14';
    const filled = {
        ...candidateDraft(),
        full_name: 'Siti',
        email: 'siti@contoh.com',
        method: 'written',
        obtained_on: today,
    };

    it('asks for a name and one way of reaching the person', () => {
        expect(candidateProblems(filled, today, true)).toEqual({});
        expect(candidateProblems({ ...filled, full_name: ' ', email: '' }, today, true)).toEqual({
            full_name: 'Isi nama lengkapnya.',
            email: 'Isi email atau nomor telepon.',
        });
        expect(candidateProblems({ ...filled, email: 'siti' }, today, true).email).toBe('Email tidak valid.');
        expect(candidateProblems({ ...filled, phone: '12' }, today, true).phone).toBe(
            'Nomor telepon 9 sampai 15 angka.',
        );
        expect(candidateProblems({ ...filled, full_name: '=1+1' }, today, true).full_name).toBe(
            'Nama tidak boleh diawali =, +, -, atau @.',
        );
        expect(candidateProblems({ ...filled, birth_date: today }, today, true).birth_date).toBe(
            'Tanggal lahir harus sebelum hari ini.',
        );
    });

    it('asks how and when consent was obtained only for a new candidate', () => {
        const without = { ...filled, method: '', obtained_on: '' };

        expect(Object.keys(candidateProblems(without, today, true))).toEqual(['method', 'obtained_on']);
        expect(candidateProblems(without, today, false)).toEqual({});
    });

    it('wants the signed form when that is the way consent was given', () => {
        const form = { method: 'uploaded_form', obtained_on: today, evidence: null };

        expect(consentProblems(form, today).evidence).toBe('Unggah formulir yang ditandatangani.');
        expect(consentProblems({ ...form, method: 'verbal' }, today)).toEqual({});
        expect(consentProblems({ ...form, method: 'verbal', obtained_on: '2026-12-15' }, today).obtained_on).toBe(
            'Tanggal persetujuan tidak boleh di masa depan.',
        );
    });

    it('stops a file that is too large or of the wrong kind before it is sent', () => {
        const file = (name: string, size: number) => ({ name, size }) as File;

        expect(fileProblem(file('cv.pdf', 1000), ['pdf', 'docx'])).toBeNull();
        expect(fileProblem(file('cv.DOCX', 1000), ['pdf', 'docx'])).toBeNull();
        expect(fileProblem(file('cv.html', 1000), ['pdf', 'docx'])).toBe('Berkas harus PDF atau DOCX.');
        expect(fileProblem(file('cv.pdf', 5 * 1024 * 1024 + 1), ['pdf', 'docx'])).toBe(
            'Ukuran berkas paling besar 5 MB.',
        );
    });

    it('shows a phone number with its country code', () => {
        expect(phoneShown('6281234567890')).toBe('+6281234567890');
        expect(phoneShown(null)).toBe('');
    });

    it('sends a kept foreign number back as the foreign number it is', () => {
        // Without its plus, a number starting with 8 would be read as an Indonesian mobile.
        expect(candidateDraft(detail({ phone: '8613800138000' })).phone).toBe('+8613800138000');
        expect(candidateDraft(detail({ phone: null })).phone).toBe('');
    });

    it('sends only the filters that narrow something', () => {
        expect(searchPayload({ q: ' siti ', source: 'all', status: 'active', talent_pool: 'all' }, 2)).toEqual({
            q: 'siti',
            status: 'active',
            page: 2,
        });
        expect(searchPayload({ q: '', source: 'agency', status: 'all', talent_pool: 'yes' }, 1)).toEqual({
            source: 'agency',
            talent_pool: true,
        });
    });
});

describe('searching the candidates', () => {
    it('says which tenant the page was opened for, as every write does', () => {
        const list = useCandidateList('t1', () => ({
            filters: { source: null, status: null, talent_pool: null },
            search: null,
        }));
        list.query.q = 'siti@contoh.com';
        list.show();

        expect(posted).toHaveBeenCalledWith(
            '/ats/candidate-searches',
            { tenant: 't1', q: 'siti@contoh.com' },
            expect.anything(),
        );
    });
});

describe('the candidate list', () => {
    it('invites the first candidate when there is none', async () => {
        const text = await show(CandidatesPage, listProps);

        expect(text).toContain('Belum ada kandidat');
        expect(text).toContain('Tambah kandidat');
        expect(text).toContain('Impor berkas');
    });

    it('says a search found nothing rather than that there is nobody', async () => {
        const text = await show(CandidatesPage, { ...listProps, search: 'zz' });

        expect(text).toContain('Tidak ada kandidat yang cocok');
        expect(text).not.toContain('Belum ada kandidat');
    });

    it('lists who there is, without their contacts', async () => {
        const text = await show(CandidatesPage, {
            ...listProps,
            candidates: paged([row(), row({ id: 8, full_name: 'Budi', consent_until: null, consent_covers: false })]),
        });

        expect(text).toContain('Siti Aminah');
        expect(text).toContain('Bursa kerja');
        expect(text).toContain('Persetujuan berlaku sampai 14 Desember 2027');
        expect(text).toContain('Belum ada persetujuan');
        expect(text).not.toContain('@');
    });
});

describe('one candidate', () => {
    const props = {
        tenant: 't1',
        today: '2026-12-14',
        consent,
        applications: [],
        openings: [],
        retention: { requests: [], kept_until: null },
    };

    it('shows the contacts and says what is still missing', async () => {
        const text = await show(CandidatePage, { ...props, candidate: detail() });

        expect(text).toContain('siti@contoh.com');
        expect(text).toContain('+6281234567890');
        expect(text).toContain('Belum ada CV');
        expect(text).toContain('Belum ada persetujuan');
        expect(text).not.toContain('Kemungkinan duplikat');
    });

    it('says until when the data is kept and what the candidate asked', async () => {
        const text = await show(CandidatePage, {
            ...props,
            candidate: detail({ shared_cv: { name: 'cv-tanpa-kontak.pdf' } }),
            retention: {
                requests: [
                    {
                        id: 3,
                        kind: 'erasure',
                        method: 'email',
                        received_on: '2026-12-10',
                        recorded_by: 'Rina',
                        state: 'waiting',
                        ended_on: null,
                    },
                ],
                kept_until: null,
            },
        });

        expect(text).toContain('Data ini dibuang pada jalannya retensi berikutnya');
        expect(text).toContain('Meminta datanya dihapus');
        expect(text).toContain('Batalkan catatan ini');
        expect(text).not.toContain('Catat permintaan kandidat');
        expect(text).toContain('cv-tanpa-kontak.pdf');
    });

    it('dates the record by the company day, not the UTC one', async () => {
        // 06.30 on the 15th in Jakarta.
        const candidate = detail({ created_at: '2026-12-14T23:30:00Z' });

        const text = await show(CandidatePage, { ...props, candidate });

        expect(text).toContain('15 Desember 2026');
    });

    it('offers to record a request while none waits', async () => {
        const text = await show(CandidatePage, {
            ...props,
            candidate: detail(),
            retention: { requests: [], kept_until: '2027-12-14' },
        });

        expect(text).toContain('Data disimpan sampai 14 Desember 2027.');
        expect(text).toContain('Catat permintaan kandidat');
    });

    it('offers to fold in a record that looks like the same person', async () => {
        const text = await show(CandidatePage, {
            ...props,
            candidate: detail({ duplicates: [{ id: 9, full_name: 'Siti A', match: 'phone' }] }),
        });

        expect(text).toContain('Kemungkinan duplikat');
        expect(text).toContain('Siti A');
        expect(text).toContain('Telepon sama');
    });
});

describe('importing candidates', () => {
    const props = {
        tenant: 't1',
        today: '2026-12-14',
        consent,
        columns: ['full_name', 'email', 'phone', 'birth_date', 'source', 'source_note'],
        max_rows: 5000,
        max_bytes: 5 * 1024 * 1024,
        preview: null,
    };
    const preview = (errors: number): ImportPreview => ({
        new: 1,
        duplicate: 1,
        error: errors,
        rows: [
            { row: 2, name: 'Siti', outcome: 'new', message: '', existing_id: null },
            { row: 3, name: 'Budi', outcome: 'duplicate', message: 'Email sama', existing_id: 4 },
            ...(errors
                ? [
                      {
                          row: 4,
                          name: 'Cici',
                          outcome: 'error' as const,
                          message: 'Email tidak valid.',
                          existing_id: null,
                      },
                  ]
                : []),
        ],
    });

    it('explains the file and the consent it stands for', async () => {
        const text = await show(CandidateImportPage, props);

        expect(text).toContain('full_name');
        expect(text).toContain(consent.text);
        expect(text).toContain('Periksa berkas');
        expect(text).not.toContain('Hasil pemeriksaan');
    });

    it('shows what the file would do before anything is saved', async () => {
        const text = await show(CandidateImportPage, { ...props, preview: preview(0) });

        expect(text).toContain('Hasil pemeriksaan');
        expect(text).toContain('1 baris baru');
        expect(text).toContain('1 duplikat');
        expect(text).toContain('Impor 1 kandidat');
    });

    it('offers no import while a row is wrong', async () => {
        const text = await show(CandidateImportPage, { ...props, preview: preview(1) });

        expect(text).toContain('Email tidak valid.');
        expect(text).toContain('Perbaiki berkas lalu periksa lagi');
        expect(text).not.toContain('Impor 1 kandidat');
    });
});
