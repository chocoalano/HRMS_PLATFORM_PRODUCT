/** A run's status moves on by itself: the page asks again while it waits, and stops when it is over. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { effectScope, ref } from 'vue';

import type { Run } from '../types';
import { useReportRuns } from './useReportRuns';

const run = (status: Run['status']): Run =>
    ({ id: 'u', report_id: 'r', status, kind: 'run', error: null, output_available: status === 'succeeded' }) as Run;

describe('following a run', () => {
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => vi.useRealTimers());

    it('asks again until the run is over, and the status changes as the answers come', async () => {
        const current = ref(run('queued'));
        const answers: Run['status'][] = ['running', 'running', 'succeeded'];
        const reload = vi.fn(async () => {
            current.value = run(answers.shift() ?? 'succeeded');
        });
        const scope = effectScope();
        const followed = scope.run(() => useReportRuns(() => current.value, { reload, interval: 1000 }))!;

        expect(followed.status.value).toBe('queued');
        expect(followed.polling.value).toBe(true);

        await vi.advanceTimersByTimeAsync(1000);
        expect(followed.status.value).toBe('running');
        await vi.advanceTimersByTimeAsync(2000);
        expect(followed.status.value).toBe('succeeded');
        expect(followed.polling.value).toBe(false);

        // Nothing more is asked once it is over.
        const asked = reload.mock.calls.length;
        await vi.advanceTimersByTimeAsync(10_000);
        expect(reload.mock.calls.length).toBe(asked);
        scope.stop();
    });

    it('does not ask at all for a run that is over, or one that failed', async () => {
        const reload = vi.fn();
        for (const status of ['succeeded', 'failed', 'expired', 'cancelled'] as const) {
            const scope = effectScope();
            const followed = scope.run(() => useReportRuns(() => run(status), { reload, interval: 1000 }))!;
            await vi.advanceTimersByTimeAsync(5000);

            expect(followed.polling.value).toBe(false);
            scope.stop();
        }
        expect(reload).not.toHaveBeenCalled();
    });

    it('stops asking when the page goes away', async () => {
        const reload = vi.fn();
        const scope = effectScope();
        scope.run(() => useReportRuns(() => run('queued'), { reload, interval: 1000 }));
        await vi.advanceTimersByTimeAsync(1000);
        scope.stop();
        const asked = reload.mock.calls.length;
        await vi.advanceTimersByTimeAsync(5000);

        expect(asked).toBe(1);
        expect(reload.mock.calls.length).toBe(asked);
    });
});
