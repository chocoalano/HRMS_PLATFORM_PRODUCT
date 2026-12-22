import { router, useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { onboardingRoutes } from '../api/onboarding';
import {
    conversionDraft,
    conversionPayload,
    conversionProblems,
    templateProblem,
    type ConversionProblems,
} from '../schemas/onboarding';
import type {
    ConversionDraft,
    ConversionSuggestion,
    Match,
    OnRecord,
    OnboardingTask,
    Template,
} from '../types/onboarding';

type Problems = Record<string, string | undefined>;

export function useConversion(
    tenant: string,
    application: () => number,
    context: () => { suggestion: ConversionSuggestion; matches: Match[]; onRecord?: OnRecord; offerAccepted: boolean },
) {
    const form = useForm({ tenant, ...conversionDraft(context().suggestion, context().matches) });
    const problems = ref<ConversionProblems>({});
    const refusal = computed(() => (form.errors as Problems).action);

    function errorOf(field: keyof ConversionDraft): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    function convert() {
        problems.value = conversionProblems(form, context());
        if (Object.keys(problems.value).length) return;
        form.transform((data) => ({ tenant: data.tenant, ...conversionPayload(data) })).post(
            onboardingRoutes.conversion(application()),
            { preserveScroll: true },
        );
    }

    return { form, errorOf, refusal, convert };
}

/** Finishing a task and giving it to someone. */
export function useTaskActions(tenant: string) {
    const form = useForm({ tenant, note: '', file: null as File | null });
    /** The task whose completion is being written. */
    const finishing = ref<OnboardingTask | null>(null);
    const problem = ref('');
    const refusal = ref('');

    const fileError = computed(() => problem.value || (form.errors as Problems).file);
    const noteError = computed(() => (form.errors as Problems).note);

    function ask(task: OnboardingTask) {
        form.note = '';
        form.file = null;
        form.clearErrors();
        problem.value = '';
        refusal.value = '';
        finishing.value = task;
    }

    const close = () => (finishing.value = null);

    function confirm() {
        const task = finishing.value;
        if (!task) return;
        problem.value = task.requires_evidence && !form.file ? 'Unggah berkas bukti tugas ini.' : '';
        if (problem.value) return;
        form.transform(({ tenant, note, file }) => ({
            tenant,
            ...(note.trim() ? { note } : {}),
            ...(file ? { file } : {}),
        })).post(onboardingRoutes.completion(task.id), {
            preserveScroll: true,
            forceFormData: true,
            onSuccess: close,
            onError: (errors) => {
                // What neither a note nor a file can put right is said on the page instead.
                const said = (errors as Problems).action;
                if (said) {
                    refusal.value = said;
                    close();
                }
            },
        });
    }

    function assign(task: OnboardingTask, owner: string) {
        refusal.value = '';
        router.put(
            onboardingRoutes.owner(task.id),
            { tenant, ...(owner ? { owner_employee_id: Number(owner) } : {}) },
            {
                preserveScroll: true,
                onError: (errors) => (refusal.value = Object.values(errors)[0] ?? ''),
            },
        );
    }

    return { form, finishing, fileError, noteError, refusal, ask, confirm, close, assign };
}

export function useTemplates(tenant: string) {
    const form = useForm({
        tenant,
        id: null as number | null,
        department_id: null as number | null,
        name: '',
        items: [] as Template['items'],
    });
    const editing = ref(false);
    const problem = ref('');
    const refusal = computed(() => problem.value || Object.values(form.errors as Problems)[0]);

    /** Changing a saved template, or writing one that starts as a copy of another. */
    function open(template: Template) {
        form.id = template.id;
        form.department_id = template.department_id;
        form.name = template.name;
        form.items = template.items.map((item) => ({ ...item, depends_on: [...item.depends_on] }));
        form.clearErrors();
        problem.value = '';
        editing.value = true;
    }

    function save() {
        problem.value = templateProblem(form) ?? '';
        if (problem.value) return;
        form.post(onboardingRoutes.templates, { preserveScroll: true, onSuccess: () => (editing.value = false) });
    }

    function remove(id: number, done: () => void) {
        router.delete(onboardingRoutes.template(id), { data: { tenant }, preserveScroll: true, onSuccess: done });
    }

    return { form, editing, refusal, open, save, remove };
}
