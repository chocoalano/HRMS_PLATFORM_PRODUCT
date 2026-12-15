import { useStorage } from '@vueuse/core';
import { computed, ref, shallowRef } from 'vue';

/** One stop of a page's tour: `target` is the `data-tour` name of what it points at. */
export type TourStep = { target: string; title: string; text: string };

/** The element a step points at, when it is on the screen. */
export function findTarget(target: string) {
    const element = document.querySelector<HTMLElement>(`[data-tour="${target}"]`);

    return element?.getClientRects().length ? element : null;
}

/**
 * Walks a page's steps, leaving out those whose element is not there: a button the person may not
 * use, or a list that is still empty.
 */
export function useTour(
    id: string,
    steps: () => TourStep[],
    find: (target: string) => HTMLElement | null = findTarget,
) {
    const seen = useStorage(`tur:${id}`, false);
    const muted = useStorage('tur:mati', false);
    const found = shallowRef<(TourStep & { element: HTMLElement })[]>([]);
    const index = ref(0);

    function start() {
        found.value = steps().flatMap((step) => {
            const element = find(step.target);

            return element ? [{ ...step, element }] : [];
        });
        index.value = 0;
    }

    function close() {
        if (found.value.length) {
            seen.value = true;
        }
        found.value = [];
    }

    return {
        current: computed(() => found.value[index.value] ?? null),
        index,
        total: computed(() => found.value.length),
        start,
        /** Starts by itself: on the first visit, unless tours were switched off. */
        offer() {
            if (!muted.value && !seen.value) {
                start();
            }
        },
        next() {
            if (index.value + 1 < found.value.length) {
                index.value += 1;
            } else {
                close();
            }
        },
        back() {
            index.value = Math.max(0, index.value - 1);
        },
        close,
        mute() {
            muted.value = true;
            close();
        },
    };
}
