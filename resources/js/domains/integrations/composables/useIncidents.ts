import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { integrationsRoutes } from '../api/routes';
import { minutesProblem, noteProblem, openProblems } from '../schemas/incident';
import type { SlaTarget } from '../types';

/** Opening an incident: how bad it is, what it is, and what it points at. */
export function useIncidentForm(tenant: string) {
    const form = useForm({ tenant, severity: 'S3', title: '', reference_kind: '', reference_id: '' });
    const problems = ref<Partial<Record<'title' | 'reference_kind' | 'reference_id', string>>>({});

    function open(done?: () => void) {
        problems.value = openProblems(form);
        if (Object.keys(problems.value).length > 0) return;
        form.transform((data) => ({
            ...data,
            title: data.title.trim(),
            reference_id: data.reference_id.trim(),
        })).post(integrationsRoutes.incidents, {
            preserveScroll: true,
            onSuccess: () => {
                form.reset('title', 'reference_kind', 'reference_id');
                done?.();
            },
        });
    }

    return { form, problems, open };
}

type Asking = { step: 'mitigate' | 'resolve'; id: number };

/** Taking an incident up needs no more than the press; holding it back and closing it need a note. */
export function useIncidentStep(tenant: string) {
    const form = useForm({ tenant, note: '' });
    const asking = ref<Asking | null>(null);
    const note = ref('');
    const problem = ref<string | null>(null);

    function acknowledge(id: number) {
        form.transform(() => ({ tenant })).post(integrationsRoutes.acknowledgement(id), { preserveScroll: true });
    }

    function ask(step: Asking['step'], id: number) {
        note.value = '';
        problem.value = null;
        asking.value = { step, id };
    }

    function submit() {
        const current = asking.value;
        if (!current) return;
        problem.value = noteProblem(note.value);
        if (problem.value) return;
        const address = current.step === 'mitigate' ? integrationsRoutes.mitigation : integrationsRoutes.resolution;
        form.transform(() => ({ tenant, note: note.value.trim() })).post(address(current.id), {
            preserveScroll: true,
            onSuccess: () => {
                asking.value = null;
                note.value = '';
            },
        });
    }

    return { form, asking, note, problem, acknowledge, ask, submit };
}

/** What the client agreed to for a severity. A target left empty is none. */
export function useSlaTarget(tenant: string, current: SlaTarget) {
    const form = useForm({
        tenant,
        respond_minutes: current.respond_minutes === null ? '' : String(current.respond_minutes),
        restore_minutes: current.restore_minutes === null ? '' : String(current.restore_minutes),
    });
    const problems = ref<Partial<Record<'respond_minutes' | 'restore_minutes', string>>>({});

    function save() {
        const found: typeof problems.value = {};
        const respond = minutesProblem(form.respond_minutes);
        const restore = minutesProblem(form.restore_minutes);
        if (respond) found.respond_minutes = respond;
        if (restore) found.restore_minutes = restore;
        problems.value = found;
        if (Object.keys(found).length > 0) return;
        const minutes = (typed: string) => (typed.trim() === '' ? null : Number(typed));
        form.transform((data) => ({
            tenant: data.tenant,
            respond_minutes: minutes(data.respond_minutes),
            restore_minutes: minutes(data.restore_minutes),
        })).put(integrationsRoutes.slaTarget(current.severity), { preserveScroll: true });
    }

    return { form, problems, save };
}
