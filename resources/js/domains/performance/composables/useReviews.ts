import { router, useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { performanceRoutes } from '../api/performance';
import { reviewDraft, reviewPayload, reviewProblem, type ReviewDraft } from '../schemas/performance';
import type { Answers } from '../types/performance';

type Problems = Record<string, string | undefined>;

/** Asking for peers, and answering such a request. */
export function usePeers(tenant: string) {
    const form = useForm({ tenant, peer_ids: [] as number[] });
    const busy = ref(false);
    const refusal = ref('');

    const error = computed(() => (form.errors as Problems).peer_ids || refusal.value);

    const sent = {
        preserveScroll: true,
        onStart: () => {
            busy.value = true;
            refusal.value = '';
        },
        onError: (errors: Record<string, string>) => (refusal.value = errors.peer_ids ?? ''),
        onFinish: () => (busy.value = false),
    };

    function propose(cycle: number) {
        refusal.value = '';
        form.post(performanceRoutes.proposePeers(cycle), {
            preserveScroll: true,
            onSuccess: () => (form.peer_ids = []),
        });
    }

    function decide(proposal: number, approved: boolean) {
        router.put(performanceRoutes.proposal(proposal), { tenant, approved }, sent);
    }

    function withdraw(proposal: number) {
        router.delete(performanceRoutes.proposal(proposal), { ...sent, data: { tenant } });
    }

    return { form, busy, error, propose, decide, withdraw };
}

/** Filling in one review: keeping a draft, and sending it once. */
export function useReviewForm(
    tenant: string,
    assignment: number,
    competencies: { competency_id: number }[],
    answers: Answers | null,
) {
    const form = useForm({ tenant, ...reviewDraft(competencies, answers) });
    const sending = ref(false);
    const problem = ref('');

    const error = computed(
        () => problem.value || (form.errors as Problems).answers || (form.errors as Problems).summary || '',
    );

    const shaped = () => form.transform((data) => ({ tenant, ...reviewPayload(data as unknown as ReviewDraft) }));

    function save() {
        problem.value = '';
        shaped().put(performanceRoutes.review(assignment), { preserveScroll: true });
    }

    /** Sending cannot be undone, so it is asked about first, once nothing is missing. */
    function ask() {
        problem.value = reviewProblem(form as unknown as ReviewDraft);
        if (!problem.value) sending.value = true;
    }

    function send() {
        shaped().post(performanceRoutes.reviewSubmission(assignment), {
            preserveScroll: true,
            onFinish: () => (sending.value = false),
        });
    }

    return { form, sending, error, save, ask, send };
}
