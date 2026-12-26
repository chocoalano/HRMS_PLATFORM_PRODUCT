import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { analyticsRoutes } from '../api/routes';
import { noteProblem } from '../schemas/dashboard';

/** Certifying a metric at the version in force, with what the figure was checked against. */
export function useCertification(tenant: string, metric: string, metricClass: string) {
    const form = useForm({ tenant, validation_note: '' });
    const problem = ref<string | null>(null);

    function certify(done?: () => void) {
        problem.value = noteProblem(form.validation_note, metricClass);
        if (problem.value) {
            return;
        }
        form.transform((data) => ({ ...data, validation_note: data.validation_note.trim() })).put(
            analyticsRoutes.certification(metric),
            { preserveScroll: true, onSuccess: () => done?.() },
        );
    }

    return { form, problem, certify };
}

/** Naming who answers for a metric. */
export function useOwner(tenant: string, metric: string, current: string) {
    const form = useForm({ tenant, owner: current });
    const problem = ref<string | null>(null);

    function assign(done?: () => void) {
        problem.value = form.owner === '' ? 'Pilih pemilik metrik.' : null;
        if (problem.value) {
            return;
        }
        form.put(analyticsRoutes.owner(metric), { preserveScroll: true, onSuccess: () => done?.() });
    }

    return { form, problem, assign };
}
