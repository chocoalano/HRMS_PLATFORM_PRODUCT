import { router, useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { performanceRoutes } from '../api/performance';
import { feedbackProblems } from '../schemas/performance';
import type { Visibility } from '../types/performance';

type Problems = Record<string, string | undefined>;

const key = () => Math.random().toString(36).slice(2) + Date.now().toString(36);

/** Writing feedback or kudos. */
export function useFeedbackForm(tenant: string, first: Visibility) {
    const form = useForm({
        tenant,
        recipient_id: null as number | null,
        visibility: first,
        feedback_text: '',
        client_key: '',
    });
    const open = ref(false);
    const problems = ref<Problems>({});
    const errorOf = (field: string) => problems.value[field] ?? (form.errors as Problems)[field];

    function ask() {
        form.recipient_id = null;
        form.visibility = first;
        form.feedback_text = '';
        form.client_key = key();
        form.clearErrors();
        problems.value = {};
        open.value = true;
    }

    function send() {
        problems.value = feedbackProblems(form);
        if (Object.keys(problems.value).length) return;
        form.post(performanceRoutes.feedback, { preserveScroll: true, onSuccess: () => (open.value = false) });
    }

    return { form, open, errorOf, ask, send };
}

/** Taking one back, after asking. */
export function useRemoval(tenant: string) {
    const removing = ref<number | null>(null);
    const busy = ref(false);

    function remove() {
        if (removing.value === null) return;
        router.delete(performanceRoutes.feedbackItem(removing.value), {
            data: { tenant },
            preserveScroll: true,
            onStart: () => (busy.value = true),
            onFinish: () => {
                busy.value = false;
                removing.value = null;
            },
        });
    }

    return { removing, busy, remove };
}
