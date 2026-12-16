import { useForm } from '@inertiajs/vue3';

import { attendanceRoutes } from '../api/routes';

/** The addresses every site accepts, besides the ones it lists itself. */
export function useNetworks(tenant: string, saved: string) {
    const form = useForm({ tenant, allowed_networks: saved });

    function save() {
        form.put(attendanceRoutes.networks, { preserveScroll: true });
    }

    return { form, save };
}
