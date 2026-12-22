/**
 * The forms of a candidate: what they start with, and what can be told before sending them. The server
 * checks everything again.
 */
import type { CandidateDetail, CandidateDraft, ListQuery } from '../types/candidate';

export const MAX_FILE_BYTES = 5 * 1024 * 1024;

export function candidateDraft(found?: CandidateDetail): CandidateDraft {
    return {
        full_name: found?.full_name ?? '',
        email: found?.email ?? '',
        // With its plus: without it, a foreign number starting with 8 is read as an Indonesian one.
        phone: phoneShown(found?.phone ?? null),
        birth_date: found?.birth_date ?? '',
        source: found?.source ?? 'other',
        source_note: found?.source_note ?? '',
        method: '',
        obtained_on: '',
        evidence: null,
    };
}

type Problems = Partial<Record<keyof CandidateDraft, string>>;

const EMAIL = /^[^@]+@[^@.]+(\.[^@.]+)+$/;

/** A number written with spaces, dashes, dots or brackets, with 9 to 15 digits once normalised. */
function phoneSound(typed: string): boolean {
    const bare = typed.replace(/[\s\-.()]/g, '');
    if (!/^\+?\d+$/.test(bare)) return false;
    let digits = bare.replace(/^\+|^00/, '');
    if (!bare.startsWith('+') && !bare.startsWith('00')) digits = digits.replace(/^0/, '62').replace(/^8/, '628');
    digits = digits.replace(/^620/, '62');

    return digits.length >= 9 && digits.length <= 15;
}

export function consentProblems(
    form: { method: string; obtained_on: string; evidence: File | null },
    today: string,
): Problems {
    const problems: Problems = {};
    if (!form.method) problems.method = 'Pilih cara persetujuan diperoleh.';
    if (!form.obtained_on) problems.obtained_on = 'Isi tanggal persetujuan.';
    else if (form.obtained_on > today) problems.obtained_on = 'Tanggal persetujuan tidak boleh di masa depan.';
    if (form.method === 'uploaded_form' && !form.evidence) {
        problems.evidence = 'Unggah formulir yang ditandatangani.';
    }

    return problems;
}

export function candidateProblems(draft: CandidateDraft, today: string, creating: boolean): Problems {
    const problems: Problems = {};
    const name = draft.full_name.trim();
    if (!name) problems.full_name = 'Isi nama lengkapnya.';
    else if (/^[=+\-@]/.test(name)) problems.full_name = 'Nama tidak boleh diawali =, +, -, atau @.';
    const email = draft.email.replace(/\s/g, '');
    const phone = draft.phone.trim();
    if (!email && !phone) problems.email = 'Isi email atau nomor telepon.';
    else if (email && !EMAIL.test(email)) problems.email = 'Email tidak valid.';
    if (phone && !phoneSound(phone)) problems.phone = 'Nomor telepon 9 sampai 15 angka.';
    if (draft.birth_date && draft.birth_date >= today) {
        problems.birth_date = 'Tanggal lahir harus sebelum hari ini.';
    }

    return creating ? { ...problems, ...consentProblems(draft, today) } : problems;
}

/** Why a chosen file would be refused, when its size or its name already says so. */
export function fileProblem(file: File, kinds: string[]): string | null {
    const extension = file.name.split('.').pop()?.toLowerCase() ?? '';
    if (!kinds.includes(extension)) {
        const names = kinds.map((kind) => kind.toUpperCase());
        const last = names.pop();

        return `Berkas harus ${names.length ? `${names.join(', ')} atau ` : ''}${last}.`;
    }

    return file.size > MAX_FILE_BYTES ? 'Ukuran berkas paling besar 5 MB.' : null;
}

/** A stored number with its country code. */
export function phoneShown(phone: string | null): string {
    return phone ? `+${phone}` : '';
}

/** What a search sends: only what narrows the list. */
export function searchPayload(query: ListQuery, page: number) {
    const q = query.q.trim();

    return {
        ...(q ? { q } : {}),
        ...(query.source !== 'all' ? { source: query.source } : {}),
        ...(query.status !== 'all' ? { status: query.status } : {}),
        ...(query.talent_pool !== 'all' ? { talent_pool: query.talent_pool === 'yes' } : {}),
        ...(page > 1 ? { page } : {}),
    };
}
