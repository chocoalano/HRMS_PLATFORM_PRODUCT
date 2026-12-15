import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { organizationRoutes } from '../api/routes';

/** Proposing who reports to whom, and ending a dotted line. */
export function useReportingLines(tenant: string) {
    const lineForm = useForm({
        tenant,
        employee_id: '',
        manager_id: '',
        kind: 'primary',
        effective_from: '',
        reason: '',
    });

    function propose() {
        lineForm.post(organizationRoutes.reportingLines, {
            preserveScroll: true,
            onSuccess: () => {
                lineForm.employee_id = '';
                lineForm.manager_id = '';
                lineForm.kind = 'primary';
                lineForm.effective_from = '';
                lineForm.reason = '';
            },
        });
    }

    /** The dotted line being ended, if any. */
    const ending = ref<number | null>(null);
    const endForm = useForm({ tenant, last_day: '', reason: '' });

    function startEnding(line: number) {
        endForm.clearErrors();
        endForm.last_day = '';
        endForm.reason = '';
        ending.value = line;
    }

    function end() {
        if (ending.value === null) {
            return;
        }
        endForm.put(organizationRoutes.reportingLine(ending.value), {
            preserveScroll: true,
            onSuccess: () => (ending.value = null),
        });
    }

    return { lineForm, propose, ending, endForm, startEnding, end };
}
