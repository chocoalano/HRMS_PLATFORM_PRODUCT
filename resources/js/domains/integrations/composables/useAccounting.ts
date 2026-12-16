import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { integrationsRoutes } from '../api/routes';
import type { Endpoint, Reader } from '../types';

/** The accounting endpoint: the address, whether it is in use, and a new secret when one is given. */
export function useAccounting(tenant: string, endpoint: Endpoint | null) {
    const form = useForm({
        tenant,
        url: endpoint?.url ?? '',
        signing_secret: '',
        active: endpoint?.active ?? true,
    });
    /** A secret made here is shown once, so that it can be copied to the accounting system. */
    const shown = ref(false);

    function save() {
        form.put(integrationsRoutes.accounting, {
            preserveScroll: true,
            onSuccess: () => {
                form.reset('signing_secret');
                shown.value = false;
            },
        });
    }

    return { form, shown, save };
}

export function useTest(tenant: string) {
    const form = useForm({ tenant });

    return { form, test: () => form.post(integrationsRoutes.test, { preserveScroll: true }) };
}

export function useResend(tenant: string) {
    const form = useForm({ tenant });
    const resending = ref<number | null>(null);

    function resend() {
        if (resending.value === null) return;
        form.post(integrationsRoutes.resend(resending.value), {
            preserveScroll: true,
            onFinish: () => (resending.value = null),
        });
    }

    return { form, resending, resend };
}

/** The receipt reader: whether it is on, where it is, and a new secret when one is given. */
export function useReceiptReader(tenant: string, reader: Reader) {
    const form = useForm({
        tenant,
        enabled: reader.enabled,
        provider: reader.provider as string,
        url: reader.url ?? '',
        secret: '',
        sandbox: reader.sandbox as string,
        declared: false,
    });
    const shown = ref(false);

    function save() {
        form.put(integrationsRoutes.receipts, {
            preserveScroll: true,
            onSuccess: () => {
                form.reset('secret', 'declared');
                shown.value = false;
            },
        });
    }

    return { form, shown, save };
}
