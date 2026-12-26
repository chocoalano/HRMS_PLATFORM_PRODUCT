import { router } from '@inertiajs/vue3';
import { computed, onScopeDispose, watch } from 'vue';

import { isWorking } from '../schemas/report';
import type { Run } from '../types';

/**
 * Follows a run that is waiting or working: the page asks the server again, for the run and what was
 * asked of it, until it is over. A run that is over is never asked about.
 */
export function useReportRuns(run: () => Run, options: { reload?: () => unknown; interval?: number } = {}) {
    const interval = options.interval ?? 3000;
    const reload = options.reload ?? (() => router.reload({ only: ['run', 'exports'] }));
    const status = computed(() => run().status);
    const polling = computed(() => isWorking(status.value));
    let timer: ReturnType<typeof setInterval> | undefined;
    let asking = false;

    const stop = () => {
        if (timer !== undefined) clearInterval(timer);
        timer = undefined;
    };

    watch(
        polling,
        (working) => {
            stop();
            if (!working) return;
            timer = setInterval(async () => {
                // Not a second question while the first is on its way.
                if (asking) return;
                asking = true;
                try {
                    await reload();
                } finally {
                    asking = false;
                }
            }, interval);
        },
        { immediate: true },
    );
    onScopeDispose(stop);

    return { status, polling };
}
