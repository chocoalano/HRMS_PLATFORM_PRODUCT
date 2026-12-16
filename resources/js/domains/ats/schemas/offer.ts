/**
 * Labels of offers and what can be told about their form before sending it. The server checks
 * everything again.
 */
import { addDays, formatRupiah } from '@/shared/lib/format';
import type { Offer, OfferDraft, OfferPanel, OfferStatus, Outcome, Seats } from '../types/offer';
import { wholeOf } from './requisition';

export const offerStatusLabels: Record<OfferStatus, string> = {
    draft: 'Draf',
    pending_approval: 'Menunggu persetujuan',
    approved: 'Disetujui, belum dikirim',
    sent: 'Menunggu jawaban',
    accepted: 'Diterima kandidat',
    declined: 'Ditolak kandidat',
    expired: 'Kedaluwarsa',
    withdrawn: 'Ditarik',
    no_response: 'Tidak dijawab',
};

export function offerStatusVariant(status: OfferStatus): 'default' | 'outline' | 'destructive' {
    if (status === 'declined' || status === 'expired') return 'destructive';

    return status === 'accepted' || status === 'sent' ? 'default' : 'outline';
}

export const outcomeActions: Record<Outcome, { label: string; title: string; description: string }> = {
    accepted: {
        label: 'Catat diterima',
        title: 'Catat offer diterima?',
        description: 'Satu kursi lowongan dihitung terisi. Kandidat tetap di tahapnya sampai dijadikan karyawan.',
    },
    declined: {
        label: 'Catat ditolak',
        title: 'Catat offer ditolak kandidat?',
        description: 'Tulis alasannya agar bisa dipelajari.',
    },
    no_response: {
        label: 'Tidak ada jawaban',
        title: 'Catat tidak ada jawaban?',
        description: 'Tulis apa yang sudah dicoba untuk menghubungi kandidat.',
    },
};

/** Whether changing this offer makes a new version rather than rewriting it. */
export const makesVersion = (offer: Pick<Offer, 'status' | 'approval'>) =>
    offer.status !== 'draft' || offer.approval !== null;

/** What the form starts with: the version being changed, or the position asked for. */
export function offerDraftOf(
    panel: Pick<OfferPanel, 'today' | 'templates'>,
    position: string,
    found?: Offer,
): OfferDraft {
    return {
        template_id: found
            ? String(found.template_id)
            : panel.templates.length === 1
              ? String(panel.templates[0].id)
              : '',
        job_title: found?.job_title ?? position,
        salary: found ? String(found.salary) : '',
        start_date: found?.start_date ?? '',
        expires_on: found?.expires_on ?? addDays(panel.today, 7),
    };
}

/** What the typed pay means for the offer, to show under the field. */
export function salaryHint(typed: string, min: number, max: number): string {
    const amount = wholeOf(typed);
    const range = `Rentang permintaan ${formatRupiah(min)} – ${formatRupiah(max)}.`;
    if (!amount) return `Kotor per bulan. ${range}`;
    if (amount > max) return `${formatRupiah(amount)}, di atas maksimum: perlu persetujuan sebelum dikirim. ${range}`;

    return `${formatRupiah(amount)}. ${range}`;
}

/** The problems that need no server to see, by field. `today` is the company's date. */
export function offerProblems(draft: OfferDraft, today: string): Partial<Record<keyof OfferDraft, string>> {
    const problems: Partial<Record<keyof OfferDraft, string>> = {};
    if (!draft.template_id) problems.template_id = 'Pilih templat suratnya.';
    if (!draft.job_title.trim()) problems.job_title = 'Isi jabatan yang ditawarkan.';
    const salary = wholeOf(draft.salary);
    if (salary === null || salary < 1) problems.salary = 'Isi gaji, angka bulat lebih dari nol.';
    if (!draft.start_date) problems.start_date = 'Isi tanggal mulai bekerja.';
    else if (draft.start_date < today) problems.start_date = 'Tanggal mulai tidak boleh sudah lewat.';
    if (!draft.expires_on) problems.expires_on = 'Isi batas jawabannya.';
    else if (draft.expires_on < today) problems.expires_on = 'Batas jawaban tidak boleh sudah lewat.';

    return problems;
}

/** What is sent: the pay without dots. */
export function offerPayload(draft: OfferDraft) {
    return { ...draft, salary: String(wholeOf(draft.salary) ?? draft.salary) };
}

/** What to know about the requisition's seats before sending, when there is something. */
export function seatsNotice({ headcount, taken, offered }: Seats): { tone: 'danger' | 'warning'; text: string } | null {
    if (taken >= headcount) {
        return {
            tone: 'danger',
            text: `Semua kursi sudah terisi (${taken} dari ${headcount}). Offer baru tidak bisa dikirim atau dicatat diterima.`,
        };
    }
    if (offered >= headcount) {
        return {
            tone: 'warning',
            text: `Yang diterima dan yang menunggu jawaban sudah ${offered} untuk ${headcount} kursi.`,
        };
    }

    return null;
}
