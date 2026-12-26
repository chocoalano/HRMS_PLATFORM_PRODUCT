import { router } from '@inertiajs/vue3';
import { computed, reactive } from 'vue';

import { analyticsRoutes } from '../api/routes';
import { emptyFilters, filterAddress } from '../schemas/audit';
import type { TrailFilters } from '../types';

/** The filter of the trail: it lives in the address, so that a filtered trail can be shared and come back to. */
export function useTrail(initial: TrailFilters) {
    const filters = reactive<TrailFilters>({ ...initial });

    function visit(before?: number | null) {
        router.get(analyticsRoutes.trail, filterAddress(filters, before), { preserveScroll: true });
    }

    return {
        filters,
        /** Whether any part of the filter is filled in. */
        active: computed(() => Object.keys(filterAddress(filters)).length > 0),
        /** Narrows the trail, from its newest rows. */
        apply: () => visit(),
        /** The rows older than this one, under the same filter. */
        next: (cursor: number) => visit(cursor),
        reset: () => {
            Object.assign(filters, emptyFilters());
            visit();
        },
    };
}
