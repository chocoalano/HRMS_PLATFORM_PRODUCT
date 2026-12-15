import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { employeeRoutes } from '../api/routes';

const blank = { code: '', kind: 'laptop', name: '', serial: '', condition: '', handed_over_on: '' };

/** Handing something of the company's to an employee, and taking it back. */
export function useAssetActions(tenant: string, id: () => number) {
    const handingOver = ref(false);
    const handover = useForm({ tenant, ...blank });

    function handOver() {
        handover.post(employeeRoutes.assets(id()), {
            preserveScroll: true,
            onSuccess: () => {
                Object.assign(handover, blank);
                handingOver.value = false;
            },
        });
    }

    const returning = ref<number | null>(null);
    const giveBack = useForm({ tenant, returned_on: '', return_condition: '', outcome: 'available' });

    function startReturning(asset: number) {
        giveBack.returned_on = '';
        giveBack.return_condition = '';
        giveBack.outcome = 'available';
        giveBack.clearErrors();
        returning.value = asset;
    }

    function takeBack(asset: number) {
        giveBack.post(employeeRoutes.assetReturn(id(), asset), {
            preserveScroll: true,
            onSuccess: () => {
                returning.value = null;
            },
        });
    }

    return { handingOver, handover, handOver, returning, giveBack, startReturning, takeBack };
}
