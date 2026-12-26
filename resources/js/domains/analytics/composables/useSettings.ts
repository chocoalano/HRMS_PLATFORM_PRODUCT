import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { analyticsRoutes } from '../api/routes';
import { draftOf, watchProblems, wholeNumber, type WatchProblems } from '../schemas/settings';
import type { WatchSettings } from '../types';

/** What a tenant sets about watching access: the form starts from what is kept, and goes back to the code's. */
export function useWatchSettings(tenant: string, settings: WatchSettings, defaults: WatchSettings) {
    const form = useForm({ tenant, ...draftOf(settings) });
    const problems = ref<WatchProblems>({});

    function useDefaults() {
        Object.assign(form, draftOf(defaults));
        problems.value = {};
    }

    function save(done?: () => void) {
        problems.value = watchProblems(form);
        if (Object.keys(problems.value).length > 0) {
            return;
        }
        form.transform((data) => ({
            tenant: data.tenant,
            burst_accesses: wholeNumber(data.burst_accesses),
            burst_minutes: wholeNumber(data.burst_minutes),
            distinct_employees: wholeNumber(data.distinct_employees),
            refusals: wholeNumber(data.refusals),
            hours_from: wholeNumber(data.hours_from),
            hours_until: wholeNumber(data.hours_until),
            weekend_rest: data.weekend_rest,
        })).put(analyticsRoutes.settings, { preserveScroll: true, onSuccess: () => done?.() });
    }

    return { form, problems, useDefaults, save };
}
