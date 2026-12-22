import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { typedRupiah } from '@/shared/lib/format';
import { earnedWageRoutes } from '../api/routes';
import { newKey } from '../schemas/labels';
import type { Policy } from '../types';

/** Agreeing to the terms of one version, and withdrawing. */
export function useWithdrawing(tenant: string, termsVersion: number) {
    const consent = useForm({ tenant, terms_version: termsVersion });
    const form = useForm({ tenant, amount: '', client_key: newKey() });

    function agree() {
        consent.terms_version = termsVersion;
        consent.post(earnedWageRoutes.consents, { preserveScroll: true });
    }

    function withdraw() {
        form.transform((data) => ({ ...data, amount: typedRupiah(data.amount) })).post(earnedWageRoutes.withdrawals, {
            preserveScroll: true,
            // A withdrawal that was made needs a new key; one that was refused may be sent again as it is.
            onSuccess: () => {
                form.reset('amount');
                form.client_key = newKey();
            },
        });
    }

    return { consent, agree, form, withdraw };
}

/** What finance does with a withdrawal that failed or is not known: asks again, writes down what it found, closes it. */
export function useExceptions(tenant: string) {
    const asking = useForm({ tenant });
    const confirmation = useForm({ tenant, found: '', note: '' });
    const closure = useForm({ tenant, note: '' });
    const confirming = ref<number | null>(null);
    const closing = ref<number | null>(null);

    function refresh(id: number) {
        asking.post(earnedWageRoutes.refresh(id), { preserveScroll: true });
    }

    function confirm() {
        if (confirming.value === null) return;
        confirmation.post(earnedWageRoutes.confirmation(confirming.value), {
            preserveScroll: true,
            onSuccess: () => {
                confirmation.reset();
                confirming.value = null;
            },
        });
    }

    function close() {
        if (closing.value === null) return;
        closure.post(earnedWageRoutes.closure(closing.value), {
            preserveScroll: true,
            onSuccess: () => {
                closure.reset();
                closing.value = null;
            },
        });
    }

    return { asking, confirmation, closure, confirming, closing, refresh, confirm, close };
}

/** The company's rules, the provider, and the switch. */
export function usePolicy(tenant: string, policy: Policy) {
    const form = useForm({
        tenant,
        enabled: policy.enabled,
        provider: policy.provider as string,
        provider_url: policy.provider_url ?? '',
        secret: '',
        sandbox: policy.sandbox as string,
        percent_cap: String(policy.percent_cap),
        min_amount: String(policy.min_amount),
        max_amount: String(policy.max_amount),
        max_per_period: String(policy.max_per_period),
        min_service_months: String(policy.min_service_months),
        fee_kind: policy.fee_kind as string,
        fee_value: String(policy.fee_value),
        fee_bearer: policy.fee_bearer as string,
        terms_text: policy.terms_text,
        declared: false,
    });
    const shown = ref(false);

    function save() {
        form.transform((data) => ({
            ...data,
            min_amount: typedRupiah(data.min_amount),
            max_amount: typedRupiah(data.max_amount),
            fee_value: typedRupiah(data.fee_value),
        })).put(earnedWageRoutes.settings, {
            preserveScroll: true,
            onSuccess: () => {
                form.reset('secret', 'declared');
                shown.value = false;
            },
        });
    }

    return { form, shown, save };
}
