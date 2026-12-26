import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { analyticsRoutes } from '../api/routes';

/** Asking for the file of a run: in which format, and what for. */
export function useExportRequest(tenant: string, run: string) {
    const form = useForm({ tenant, format: 'csv', purpose: '' });

    function request() {
        form.post(analyticsRoutes.exports(run), {
            preserveScroll: true,
            onSuccess: () => form.reset('purpose'),
        });
    }

    return { form, request };
}

/** Deciding about a request for a file that waits, or taking back what was agreed to. */
export function useExportDecision(tenant: string) {
    const form = useForm({ tenant, decision: '' });
    /** The request being decided now, so that its buttons wait while the server answers. */
    const deciding = ref<number | null>(null);

    function decide(run: string, id: number, decision: 'approve' | 'reject' | 'revoke') {
        deciding.value = id;
        form.transform((data) => ({ ...data, decision })).put(analyticsRoutes.decision(run, id), {
            preserveScroll: true,
            onFinish: () => {
                deciding.value = null;
            },
        });
    }

    return { form, deciding, decide };
}
