import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { overtimeRoutes } from '../api/routes';

/** Asking for overtime, taking it back, and the rule of who earns none. */
export function useOvertime(tenant: string, level: number | null) {
    const form = useForm({ tenant, work_date: '', starts: '', ends: '', reason: '' });

    function ask() {
        form.post(overtimeRoutes.requests, { preserveScroll: true, onSuccess: () => form.reset() });
    }

    const removal = useForm({ tenant });
    const cancelling = ref<number | null>(null);

    function cancel(id: number) {
        removal.delete(overtimeRoutes.request(id), {
            preserveScroll: true,
            onFinish: () => {
                cancelling.value = null;
            },
        });
    }

    const rules = useForm({ tenant, exempt_from_level: level?.toString() ?? '' });

    function saveRules() {
        rules.put(overtimeRoutes.rules, { preserveScroll: true });
    }

    return { form, ask, removal, cancelling, cancel, rules, saveRules };
}
