import { router, useForm } from '@inertiajs/vue3';
import { reactive, ref } from 'vue';

import { candidateRoutes } from '../api/candidates';
import { candidateDraft, candidateProblems, consentProblems, fileProblem, searchPayload } from '../schemas/candidate';
import { newKey } from '../schemas/requisition';
import type { CandidateDetail, CandidateDraft, ListQuery } from '../types/candidate';

type Problems = Record<string, string | undefined>;

/** Writing down a new candidate, or correcting one. */
export function useCandidateForm(tenant: string, today: string, found?: CandidateDetail) {
    const form = useForm({ tenant, client_key: newKey(), allow_duplicate: false, ...candidateDraft(found) });
    const problems = ref<Problems>({});

    /** The field's message: what was seen before sending, or what the server answered. */
    function errorOf(field: keyof CandidateDraft): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    /** The record that already holds this person, when the server says there is one. */
    function duplicate(): { message: string; id: number } | null {
        const errors = form.errors as Problems;

        return errors.duplicate ? { message: errors.duplicate, id: Number(errors.duplicate_id) } : null;
    }

    function start(latest?: CandidateDetail) {
        Object.assign(form, { client_key: newKey(), allow_duplicate: false, ...candidateDraft(latest) });
        problems.value = {};
        form.clearErrors();
    }

    function save(done: () => void) {
        problems.value = candidateProblems(form, today, !found);
        const file = form.evidence && fileProblem(form.evidence, ['pdf', 'png', 'jpg', 'jpeg']);
        if (!found && file) problems.value.evidence = file;
        if (Object.keys(problems.value).length) return;
        const options = { preserveScroll: true, onSuccess: done };
        form.transform(({ method, obtained_on, evidence, client_key, ...details }) =>
            found ? details : { ...details, client_key, method, obtained_on, ...(evidence ? { evidence } : {}) },
        );
        if (found) form.put(candidateRoutes.candidate(found.id), options);
        else form.post(candidateRoutes.page, options);
    }

    return { form, errorOf, duplicate, start, save };
}

/** A consent obtained again, or by another way. */
export function useConsentForm(tenant: string, today: string, id: () => number) {
    const form = useForm({ tenant, method: '', obtained_on: '', evidence: null as File | null });
    const problems = ref<Problems>({});

    function errorOf(field: 'method' | 'obtained_on' | 'evidence'): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    function start() {
        Object.assign(form, { method: '', obtained_on: '', evidence: null });
        problems.value = {};
        form.clearErrors();
    }

    function save(done: () => void) {
        problems.value = consentProblems(form, today);
        const file = form.evidence && fileProblem(form.evidence, ['pdf', 'png', 'jpg', 'jpeg']);
        if (file) problems.value.evidence = file;
        if (Object.keys(problems.value).length) return;
        form.transform(({ evidence, ...data }) => ({ ...data, ...(evidence ? { evidence } : {}) }));
        form.post(candidateRoutes.consents(id()), { preserveScroll: true, onSuccess: done });
    }

    return { form, errorOf, start, save };
}

/** Uploading a CV, or replacing the one there is. `route` says which of the two. */
export function useCvForm(tenant: string, id: () => number, route: (id: number) => string = candidateRoutes.cv) {
    const form = useForm({ tenant, file: null as File | null });
    const removal = useForm({ tenant });

    function pick(file: File | null) {
        form.file = file;
        form.clearErrors();
        const problem = file && fileProblem(file, ['pdf', 'docx']);
        if (problem) form.setError('file', problem);
    }

    function save() {
        if (!form.file || (form.errors as Problems).file) return;
        form.post(route(id()), {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => {
                form.file = null;
            },
        });
    }

    function remove(done: () => void) {
        removal.delete(route(id()), { preserveScroll: true, onFinish: done });
    }

    return { form, removal, pick, save, remove };
}

/** The talent pool mark, and folding another record of the same person into this one. */
export function useCandidateActions(tenant: string, id: () => number) {
    const pool = useForm({ tenant, talent_pool: false });
    const merge = useForm({ tenant, duplicate_id: 0 });
    /** The record that waits for a yes before being folded in. */
    const folding = ref<number | null>(null);

    function setPool(talentPool: boolean) {
        pool.talent_pool = talentPool;
        pool.put(candidateRoutes.talentPool(id()), { preserveScroll: true });
    }

    function fold() {
        if (folding.value === null) return;
        merge.duplicate_id = folding.value;
        merge.post(candidateRoutes.merges(id()), {
            preserveScroll: true,
            onFinish: () => {
                folding.value = null;
            },
        });
    }

    function refusal(): string | undefined {
        return (merge.errors as Problems).duplicate_id;
    }

    return { pool, merge, folding, setPool, fold, refusal };
}

/** The list's search, filters and pages. */
export function useCandidateList(
    tenant: string,
    found: () => {
        filters: { source: string | null; status: string | null; talent_pool: boolean | null };
        search: string | null;
    },
) {
    const { filters, search } = found();
    const query = reactive<ListQuery>({
        q: search ?? '',
        source: filters.source ?? 'all',
        status: filters.status ?? 'all',
        talent_pool: filters.talent_pool === null ? 'all' : filters.talent_pool ? 'yes' : 'no',
    });

    function show(page = 1) {
        const sent = searchPayload(query, page);
        const options = { preserveState: true, preserveScroll: true };
        if (sent.q) router.post(candidateRoutes.searches, { tenant, ...sent }, options);
        else router.get(candidateRoutes.page, sent, options);
    }

    function clear() {
        Object.assign(query, { q: '', source: 'all', status: 'all', talent_pool: 'all' });
        show();
    }

    /** Whether something narrows the list, so an empty one does not mean there is nobody. */
    function narrowed(): boolean {
        const now = found();

        return Boolean(now.search) || Object.values(now.filters).some((value) => value !== null);
    }

    return { query, show, clear, narrowed };
}

/** A file of candidates: looked through first, saved only after. */
export function useCandidateImport(tenant: string, maxBytes: number) {
    const form = useForm({ tenant, file: null as File | null, method: '', obtained_on: '', confirm: false });
    /** Whether the preview on screen still speaks of what is chosen. */
    const stale = ref(false);
    const problems = ref<Problems>({});

    function errorOf(field: 'file' | 'method' | 'obtained_on'): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    function changed() {
        stale.value = true;
        problems.value = {};
        form.clearErrors();
    }

    function send(confirm: boolean, today: string) {
        problems.value = consentProblems({ ...form, evidence: null }, today);
        delete problems.value.evidence;
        if (!form.file) problems.value.file = 'Pilih berkasnya.';
        else if (form.file.size > maxBytes) problems.value.file = 'Ukuran berkas paling besar 5 MB.';
        if (Object.keys(problems.value).length) return;
        form.confirm = confirm;
        form.post(candidateRoutes.imports, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => {
                stale.value = false;
            },
        });
    }

    return { form, stale, errorOf, changed, send };
}
