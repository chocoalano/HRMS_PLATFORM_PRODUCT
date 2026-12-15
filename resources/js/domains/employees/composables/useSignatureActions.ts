import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { employeeRoutes } from '../api/routes';

/** Drafting a letter for an employee, signing and sending it, and discarding a draft. */
export function useSignatureActions(tenant: string, id: () => number) {
    const draft = useForm({ tenant, template: '', start_date: '', end_date: '' });

    function prepare() {
        draft.post(employeeRoutes.signatureRequests(id()), {
            preserveScroll: true,
            onSuccess: () => {
                draft.template = '';
                draft.start_date = '';
                draft.end_date = '';
            },
        });
    }

    const dispatch = useForm({ tenant });
    const sending = ref<number | null>(null);

    function send(request: number) {
        dispatch.post(employeeRoutes.signatureDispatch(request), {
            preserveScroll: true,
            onFinish: () => {
                sending.value = null;
            },
        });
    }

    const discarding = useForm({ tenant });
    const removing = ref<number | null>(null);

    function discard(request: number) {
        discarding.delete(employeeRoutes.signatureRequest(request), {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    return { draft, prepare, dispatch, sending, send, discarding, removing, discard };
}
