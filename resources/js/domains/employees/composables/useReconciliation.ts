import { router, useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { employeeRoutes } from '../api/routes';
import type { ReconciliationSource } from '../types';

/** Comparing a list, giving a difference to someone and settling it. */
export function useReconciliation(tenant: string) {
    const upload = useForm({ tenant, source: 'finance' as ReconciliationSource, file: null as File | null });
    const settling = ref<number | null>(null);
    const note = useForm({ tenant, resolution: '' });

    function compare() {
        upload.post(employeeRoutes.reconciliations, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => (upload.file = null),
        });
    }

    function assign(issue: number, owner: string) {
        router.put(employeeRoutes.reconciliation(issue), { tenant, owner }, { preserveScroll: true });
    }

    function startSettling(issue: number) {
        note.resolution = '';
        note.clearErrors();
        settling.value = issue;
    }

    function settle(issue: number) {
        note.put(employeeRoutes.reconciliation(issue), {
            preserveScroll: true,
            onSuccess: () => (settling.value = null),
        });
    }

    return { upload, compare, assign, settling, note, startSettling, settle };
}
