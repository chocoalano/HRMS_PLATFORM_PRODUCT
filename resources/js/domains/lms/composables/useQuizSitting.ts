import { router } from '@inertiajs/vue3';
import { computed, getCurrentInstance, onMounted, onScopeDispose, reactive, ref, watch } from 'vue';

import { lmsRoutes } from '../api/lms';
import type { Sitting } from '../types/lms';

/** How long after answers failed to arrive at the end of the time they are sent again. */
const RETRY_AFTER = 5000;

/**
 * The attempt being answered: what is chosen, and the time left. The server keeps the real clock;
 * this one only shows it, and sends what is chosen when it reaches zero.
 */
export function useQuizSitting(tenant: string, sitting: () => Sitting) {
    const chosen = reactive<Record<number, string>>({});
    const left = ref<number | null>(null);
    const sending = ref(false);
    const starting = ref(false);
    let ends = 0;
    let timer: ReturnType<typeof setInterval> | undefined;
    let retryAt = 0;
    let gone = false;

    const running = computed(() => sitting().running);
    const unanswered = computed(
        () => running.value?.questions.filter((one) => chosen[one.item] === undefined).length ?? 0,
    );

    function stop() {
        if (timer !== undefined) clearInterval(timer);
        timer = undefined;
    }

    function count() {
        stop();
        timer = setInterval(tick, 1000);
    }

    function send() {
        const attempt = running.value;
        if (!attempt || sending.value) return;
        stop();
        router.post(
            lmsRoutes.submission(sitting().enrollment_id, attempt.id),
            {
                tenant,
                answers: attempt.questions
                    .filter((one) => chosen[one.item] !== undefined)
                    .map((one) => ({ item: one.item, choice: Number(chosen[one.item]) })),
            },
            {
                onStart: () => (sending.value = true),
                onFinish: () => {
                    sending.value = false;
                    // Still the same attempt: the answers did not get there, and its time runs on.
                    if (gone || running.value?.id !== attempt.id || left.value === null) return;
                    retryAt = Date.now() >= ends ? Date.now() + RETRY_AFTER : 0;
                    count();
                },
            },
        );
    }

    function tick() {
        left.value = Math.max(0, Math.round((ends - Date.now()) / 1000));
        if (left.value === 0 && Date.now() >= retryAt) send();
    }

    function start() {
        router.post(
            lmsRoutes.attempts(sitting().enrollment_id),
            { tenant },
            {
                onStart: () => (starting.value = true),
                onFinish: () => (starting.value = false),
            },
        );
    }

    watch(
        [() => running.value?.id, () => running.value?.remaining_seconds],
        ([id], [before]) => {
            stop();
            // New figures for the same attempt set the clock again and keep what is chosen.
            if (id !== before) {
                for (const item of Object.keys(chosen)) delete chosen[Number(item)];
                retryAt = 0;
            }
            const remaining = running.value?.remaining_seconds ?? null;
            left.value = remaining;
            if (remaining === null || typeof window === 'undefined') return;
            ends = Date.now() + remaining * 1000;
            count();
        },
        { immediate: true },
    );
    onScopeDispose(() => {
        gone = true;
        stop();
    });
    // Back restores the page as it was, with the time that was left then: ask again.
    if (getCurrentInstance()) {
        onMounted(() => {
            if (running.value) router.reload({ only: ['quiz'] });
        });
    }

    return { chosen, left, sending, starting, unanswered, start, send };
}
