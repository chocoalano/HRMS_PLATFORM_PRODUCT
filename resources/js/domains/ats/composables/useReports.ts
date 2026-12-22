import { router, useForm } from '@inertiajs/vue3';
import { computed, reactive, ref } from 'vue';

import { candidateRoutes } from '../api/candidates';
import { reportRoutes } from '../api/reports';
import { requisitionRoutes } from '../api/requisitions';
import { newKey } from '../schemas/requisition';
import type { RequestDraft, RetentionSettings } from '../types/report';

type Problems = Record<string, string | undefined>;

/** The days the reports look at. */
export function usePeriod(found: () => { from: string; to: string }) {
    const period = reactive({ ...found() });

    function show() {
        router.get(reportRoutes.page, { ...period }, { preserveState: true, preserveScroll: true });
    }

    return { period, show };
}

/** Writing down what a source cost, and taking a line back. */
export function useCostForm(tenant: string, today: string) {
    const blank = () => ({ source: '', amount: '', spent_on: today, note: '' });
    const form = useForm({ tenant, client_key: newKey(), ...blank() });
    const removal = useForm({ tenant });
    const problems = ref<Problems>({});

    function errorOf(field: 'source' | 'amount' | 'spent_on' | 'note'): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    function save() {
        const amount = form.amount.replace(/[.\s]/g, '');
        problems.value = {};
        if (!form.source) problems.value.source = 'Pilih sumbernya.';
        if (!/^\d+$/.test(amount) || Number(amount) < 1) problems.value.amount = 'Isi biaya dalam rupiah bulat.';
        if (!form.spent_on) problems.value.spent_on = 'Isi tanggal biayanya.';
        else if (form.spent_on > today) problems.value.spent_on = 'Tanggal biaya tidak boleh di masa depan.';
        if (Object.keys(problems.value).length) return;
        form.transform((data) => ({ ...data, amount: Number(amount) }));
        form.post(reportRoutes.costs, {
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => {
                Object.assign(form, { client_key: newKey(), ...blank() });
            },
        });
    }

    function remove(id: number) {
        removal.delete(reportRoutes.cost(id), { preserveScroll: true, preserveState: true });
    }

    return { form, removal, errorOf, save, remove };
}

/** Writing down where a requisition was published, and ending what still runs for a finished one. */
export function useChannelPosts(tenant: string, today: string, requisition: () => number) {
    const blank = () => ({ channel: '', link: '', posted_on: today });
    const form = useForm({ tenant, client_key: newKey(), ...blank() });
    const removal = useForm({ tenant });
    const closure = useForm({ tenant });
    const problems = ref<Problems>({});
    const ending = ref(false);

    function errorOf(field: 'channel' | 'link' | 'posted_on'): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    const refusal = computed(() => (closure.errors as Problems).action);

    function save(done: () => void) {
        problems.value = {};
        const link = form.link.trim();
        if (!form.channel.trim()) problems.value.channel = 'Isi nama kanalnya.';
        if (link && !/^https?:\/\/\S+$/i.test(link)) {
            problems.value.link = 'Tautan harus diawali http:// atau https://, tanpa spasi.';
        }
        if (!form.posted_on) problems.value.posted_on = 'Isi tanggal terbit.';
        else if (form.posted_on > today) problems.value.posted_on = 'Tanggalnya tidak boleh di masa depan.';
        if (Object.keys(problems.value).length) return;
        form.post(requisitionRoutes.posts(requisition()), {
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => {
                Object.assign(form, { client_key: newKey(), ...blank() });
                done();
            },
        });
    }

    function remove(id: number) {
        removal.delete(requisitionRoutes.post(requisition(), id), { preserveScroll: true, preserveState: true });
    }

    function endRemaining() {
        closure.post(requisitionRoutes.closures(requisition()), {
            preserveScroll: true,
            onFinish: () => {
                ending.value = false;
            },
        });
    }

    return { form, removal, closure, ending, refusal, errorOf, save, remove, endRemaining };
}

/** Recording what a candidate asked, and taking a mistake back. */
export function useDataRequests(tenant: string, today: string, candidate: () => number) {
    const blank = (): RequestDraft => ({ kind: '', method: '', received_on: today });
    const form = useForm({ tenant, ...blank() });
    const cancellation = useForm({ tenant });
    const problems = ref<Problems>({});

    function errorOf(field: keyof RequestDraft): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    function start() {
        Object.assign(form, blank());
        problems.value = {};
        form.clearErrors();
    }

    function save(done: () => void) {
        problems.value = {};
        if (!form.kind) problems.value.kind = 'Pilih jenis permintaannya.';
        if (!form.method) problems.value.method = 'Pilih cara permintaan diterima.';
        if (!form.received_on) problems.value.received_on = 'Isi tanggal diterima.';
        else if (form.received_on > today) problems.value.received_on = 'Tanggalnya tidak boleh di masa depan.';
        if (Object.keys(problems.value).length) return;
        form.post(candidateRoutes.dataRequests(candidate()), { preserveScroll: true, onSuccess: done });
    }

    function cancel(id: number, done: () => void) {
        cancellation.delete(candidateRoutes.dataRequest(candidate(), id), { preserveScroll: true, onFinish: done });
    }

    return { form, cancellation, errorOf, start, save, cancel };
}

/** How long candidate data is kept, and what becomes of it then. */
export function useRetentionForm(tenant: string, max: number, found: () => RetentionSettings) {
    const form = useForm({ tenant, months: String(found().months), mode: found().mode as string });
    const problems = ref<Problems>({});
    const confirming = ref(false);

    function errorOf(field: 'months' | 'mode'): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    /** Asks once more: a shorter time or deleting removes data at the next run, for good. */
    function review() {
        problems.value = {};
        const months = Number(form.months);
        if (!Number.isInteger(months) || months < 1 || months > max) {
            problems.value.months = `Masa simpan 1 sampai ${max} bulan.`;

            return;
        }
        const now = found();
        if (months < now.months || (form.mode === 'delete' && now.mode !== 'delete')) confirming.value = true;
        else save();
    }

    function save() {
        form.transform((data) => ({ ...data, months: Number(data.months) }));
        form.put(reportRoutes.retention, {
            preserveScroll: true,
            onFinish: () => {
                confirming.value = false;
            },
        });
    }

    return { form, confirming, errorOf, review, save };
}
