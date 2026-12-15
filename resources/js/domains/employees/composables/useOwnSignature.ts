import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { employeeRoutes } from '../api/routes';

/** The person signing a letter, or refusing it with a reason. */
export function useOwnSignature(tenant: string, id: () => number) {
    const signature = useForm({ tenant, agreed: false });
    const refusing = ref(false);
    const refusal = useForm({ tenant, reason: '' });

    function sign() {
        signature.post(employeeRoutes.ownSignature(id()), { preserveScroll: true });
    }

    function refuse() {
        refusal.post(employeeRoutes.ownSignatureRefusal(id()), {
            preserveScroll: true,
            onSuccess: () => (refusing.value = false),
        });
    }

    return { signature, sign, refusing, refusal, refuse };
}
