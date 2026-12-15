import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { leaveRoutes } from '../api/routes';

/** Asking for leave, and taking a request back. */
export function useLeaveRequest(tenant: string) {
    const form = useForm({
        tenant,
        leave_type_id: '',
        starts_on: '',
        ends_on: '',
        portion: '',
        reason: '',
        attachment: null as File | null,
    });

    function ask() {
        // Half a day is one date; whole days send no portion at all.
        form.transform(({ portion, ...rest }) => (portion ? { ...rest, portion, ends_on: rest.starts_on } : rest)).post(
            leaveRoutes.requests,
            { preserveScroll: true, onSuccess: () => form.reset() },
        );
    }

    const removal = useForm({ tenant });
    const cancelling = ref<number | null>(null);

    function cancel(id: number) {
        removal.delete(leaveRoutes.request(id), {
            preserveScroll: true,
            onFinish: () => {
                cancelling.value = null;
            },
        });
    }

    return { form, ask, removal, cancelling, cancel };
}
