import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { typedRupiah } from '@/shared/lib/format';
import { cashAdvanceRoutes } from '../api/routes';
import { bpsOfPercent, percentText } from '../schemas/labels';
import type { Policy } from '../types';

/** Asking for an advance, and taking a request back. */
export function useRequest(tenant: string) {
    const form = useForm({ tenant, principal: '', tenor: '', reason: '' });

    function ask() {
        form.transform((data) => ({ ...data, principal: typedRupiah(data.principal) })).post(
            cashAdvanceRoutes.requests,
            {
                preserveScroll: true,
                onSuccess: () => form.reset(),
            },
        );
    }

    const removal = useForm({ tenant });
    const cancelling = ref<number | null>(null);

    function cancel(id: number) {
        removal.delete(cashAdvanceRoutes.request(id), {
            preserveScroll: true,
            onFinish: () => {
                cancelling.value = null;
            },
        });
    }

    return { form, ask, removal, cancelling, cancel };
}

/** What finance does with an advance: pays it out, takes the rest back, or sees to a failed installment. */
export function useKeeping(tenant: string) {
    const disbursal = useForm({ tenant, on: '', reference: '' });
    const disbursing = ref<number | null>(null);

    function disburse(id: number) {
        disbursal.post(cashAdvanceRoutes.disbursement(id), {
            preserveScroll: true,
            onSuccess: () => {
                disbursal.reset();
                disbursing.value = null;
            },
        });
    }

    const settlement = useForm({ tenant, reference: '' });
    const settling = ref<number | null>(null);

    function settle(id: number) {
        settlement.post(cashAdvanceRoutes.settlement(id), {
            preserveScroll: true,
            onSuccess: () => {
                settlement.reset();
                settling.value = null;
            },
        });
    }

    const waiver = useForm({ tenant, reason: '' });
    const waiving = ref<number | null>(null);

    function waive(id: number) {
        waiver.post(cashAdvanceRoutes.waiver(id), {
            preserveScroll: true,
            onSuccess: () => {
                waiver.reset();
                waiving.value = null;
            },
        });
    }

    const postponement = useForm({ tenant });
    const postponing = ref<number | null>(null);

    function postpone(id: number) {
        postponement.post(cashAdvanceRoutes.postponement(id), {
            preserveScroll: true,
            onFinish: () => {
                postponing.value = null;
            },
        });
    }

    return {
        disbursal,
        disbursing,
        disburse,
        settlement,
        settling,
        settle,
        waiver,
        waiving,
        waive,
        postponement,
        postponing,
        postpone,
    };
}

/** The terms a tenant lends on. */
export function usePolicy(tenant: string, current: Policy) {
    const form = useForm({
        tenant,
        ceiling_months: String(current.ceiling_months),
        max_tenor: String(current.max_tenor),
        max_open: String(current.max_open),
        min_service_months: String(current.min_service_months),
        deduction_percent: String(current.deduction_percent),
        interest_percent: percentText(current.interest_bps_per_year),
        max_interest_percent: percentText(current.max_interest_bps),
    });

    function save() {
        // The rates are asked as percentages and kept as basis points.
        form.transform(({ interest_percent, max_interest_percent, ...data }) => ({
            ...data,
            interest_bps_per_year: bpsOfPercent(interest_percent),
            max_interest_bps: bpsOfPercent(max_interest_percent),
        })).put(cashAdvanceRoutes.policy, { preserveScroll: true });
    }

    return { form, save };
}
