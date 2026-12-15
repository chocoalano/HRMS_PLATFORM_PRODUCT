import { useForm } from '@inertiajs/vue3';

import { employeeRoutes } from '../api/routes';
import type { OffboardingItem } from '../types';

/** Ticks what a person confirms about someone who left, and takes a tick back. */
export function useOffboarding(tenant: string, id: () => number) {
    const tick = useForm({ tenant });
    const untick = useForm({ tenant });

    function confirm(item: OffboardingItem) {
        tick.post(employeeRoutes.offboarding(id(), item), { preserveScroll: true });
    }

    function withdraw(item: OffboardingItem) {
        untick.delete(employeeRoutes.offboarding(id(), item), { preserveScroll: true });
    }

    return { tick, untick, confirm, withdraw };
}
