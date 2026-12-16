import { useForm } from '@inertiajs/vue3';
import { computed } from 'vue';

import { todayInZone } from '@/shared/lib/format';
import { organizationRoutes } from '../api/routes';

/** Choosing the zone the company's days are read by. */
export function useTimeZone(tenant: string, current: string) {
    const form = useForm({ tenant, time_zone: current, knows: false });

    const unchanged = computed(() => form.time_zone === current);
    /** The day it would be there right now: the whole point of the setting, shown before it is saved. */
    const dayThere = computed(() => todayInZone(new Date(), form.time_zone));

    function save() {
        form.put(organizationRoutes.timeZone, { preserveScroll: true, onSuccess: () => (form.knows = false) });
    }

    return { form, unchanged, dayThere, save };
}
