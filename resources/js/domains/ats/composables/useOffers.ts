import { useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { offerRoutes } from '../api/offers';
import { offerDraftOf, offerPayload, offerProblems } from '../schemas/offer';
import { newKey } from '../schemas/requisition';
import type { Offer, OfferDraft, OfferPanel, Outcome } from '../types/offer';

type Problems = Record<string, string | undefined>;

const blank: OfferDraft = { template_id: '', job_title: '', salary: '', start_date: '', expires_on: '' };

/** Writing an offer, or changing the one given. */
export function useOfferForm(tenant: string, application: () => number, panel: () => OfferPanel) {
    const form = useForm({ tenant, client_key: newKey(), ...blank });
    const problems = ref<Partial<Record<keyof OfferDraft, string>>>({});
    const changing = ref<Offer>();

    function errorOf(field: keyof OfferDraft): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    const refusal = computed(() => (form.errors as Problems).action);

    function start(position: string, found?: Offer) {
        changing.value = found;
        Object.assign(form, { client_key: newKey(), ...offerDraftOf(panel(), position, found) });
        problems.value = {};
        form.clearErrors();
    }

    function save(done: () => void) {
        problems.value = offerProblems(form, panel().today);
        if (Object.keys(problems.value).length) return;
        const options = { preserveScroll: true, onSuccess: done };
        form.transform((data) => ({ tenant: data.tenant, client_key: data.client_key, ...offerPayload(data) }));
        if (changing.value) form.put(offerRoutes.offer(changing.value.id), options);
        else form.post(offerRoutes.create(application()), options);
    }

    return { form, changing, errorOf, refusal, start, save };
}

export type OfferAsk = 'send' | 'submit' | 'withdraw' | Outcome;

/** Sending an offer, asking for its approval, recording the answer, and taking it back. */
export function useOfferActions(tenant: string) {
    const form = useForm({ tenant, outcome: '', reason: '' });
    /** The dialog that waits for a yes. */
    const asking = ref<{ kind: OfferAsk; offer: Offer } | null>(null);
    const problem = ref('');

    const refusal = computed(() => (form.errors as Problems).action);
    const reasonError = computed(() => problem.value || (form.errors as Problems).reason);

    function ask(kind: OfferAsk, offer: Offer) {
        form.reason = '';
        form.clearErrors();
        problem.value = '';
        asking.value = { kind, offer };
    }

    const close = () => (asking.value = null);

    function addressOf(kind: OfferAsk, id: number): string {
        if (kind === 'send') return offerRoutes.dispatch(id);
        if (kind === 'submit') return offerRoutes.submission(id);
        if (kind === 'withdraw') return offerRoutes.withdrawal(id);

        return offerRoutes.response(id);
    }

    function confirm() {
        const now = asking.value;
        if (!now) return;
        const needsReason = now.kind === 'declined' || now.kind === 'no_response';
        problem.value = needsReason && !form.reason.trim() ? 'Tulis alasannya.' : '';
        if (problem.value) return;
        const answers = now.kind === 'accepted' || needsReason;
        form.outcome = answers ? now.kind : '';
        form.transform(({ outcome, reason, ...data }) => ({
            ...data,
            ...(answers ? { outcome } : {}),
            ...(needsReason || now.kind === 'withdraw' ? { reason } : {}),
        })).post(addressOf(now.kind, now.offer.id), {
            preserveScroll: true,
            onSuccess: close,
            onError: (errors) => {
                // What no reason can put right is said on the page instead.
                if ((errors as Problems).action) close();
            },
        });
    }

    return { form, asking, refusal, reasonError, ask, confirm, close };
}
