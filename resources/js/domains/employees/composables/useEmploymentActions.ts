import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { employeeRoutes } from '../api/routes';
import type { Movement } from '../types';

const blank = {
    movement: 'renewal',
    branch_id: '',
    manager_id: '',
    employment_type: 'contract',
    effective_date: '',
    contract_end: '',
    position: '',
    department: '',
    reason: '',
    affects_salary: false,
    never_started: false,
    document_id: '',
};

/** Recording a change of someone's employment, and calling one off while it still waits. */
export function useEmploymentActions(tenant: string, id: () => number, chosen: Movement | null = null) {
    // Coming from a report with a movement chosen, the form is open on it.
    const recording = ref(chosen !== null);
    const record = useForm({ tenant, ...blank, movement: chosen ?? blank.movement });

    function save() {
        record.post(employeeRoutes.employmentChanges(id()), {
            preserveScroll: true,
            onSuccess: () => {
                Object.assign(record, blank);
                recording.value = false;
            },
        });
    }

    const cancelling = ref<number | null>(null);
    const cancellation = useForm({ tenant, reason: '' });

    function startCancelling(change: number) {
        cancellation.reason = '';
        cancellation.clearErrors();
        cancelling.value = change;
    }

    function cancel(change: number) {
        cancellation.delete(employeeRoutes.employmentChange(id(), change), {
            preserveScroll: true,
            onSuccess: () => {
                cancelling.value = null;
            },
        });
    }

    return { recording, record, save, cancelling, cancellation, startCancelling, cancel };
}
