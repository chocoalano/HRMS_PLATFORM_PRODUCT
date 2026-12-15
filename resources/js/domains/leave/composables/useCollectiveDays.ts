import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { leaveRoutes } from '../api/routes';

/** The days the whole company takes off together. */
export function useCollectiveDays(tenant: string) {
    const form = useForm({ tenant, day: '', name: '', leave_type_id: '', working_ids: [] as number[] });

    function declare() {
        // No type means no balance pays for it, so the field is left out.
        form.transform(({ leave_type_id, ...rest }) => (leave_type_id ? { ...rest, leave_type_id } : rest)).post(
            leaveRoutes.collectiveDays,
            { preserveScroll: true, onSuccess: () => form.reset() },
        );
    }

    const removal = useForm({ tenant });
    const withdrawing = ref<number | null>(null);

    function withdraw(id: number) {
        removal.delete(leaveRoutes.collectiveDay(id), {
            preserveScroll: true,
            onFinish: () => {
                withdrawing.value = null;
            },
        });
    }

    return { form, declare, removal, withdrawing, withdraw };
}
