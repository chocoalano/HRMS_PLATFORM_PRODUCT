import { router, useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { payrollRoutes } from '../api/routes';
import { typedAmount } from '../schemas/labels';
import type { SalaryLine } from '../types';

export function chooseMonth(month: string) {
    router.get(payrollRoutes.page, { month }, { preserveState: true, preserveScroll: true, replace: true });
}

/** Recording what someone is paid from a day on. */
export function useSalary(tenant: string) {
    const form = useForm({
        tenant,
        employee_id: '',
        effective_from: '',
        basic: '',
        fixed_allowance: '',
        variable_allowance: '',
        grade: '',
    });

    /** What they are paid now comes along, so that a raise is one number to change. */
    function choose(line: SalaryLine | undefined) {
        form.clearErrors();
        form.employee_id = line ? String(line.employee_id) : '';
        form.effective_from = '';
        form.basic = line?.basic?.toString() ?? '';
        form.fixed_allowance = line?.fixed_allowance?.toString() ?? '';
        form.variable_allowance = line?.variable_allowance?.toString() ?? '';
        form.grade = line?.grade ?? '';
    }

    function record() {
        form.transform((data) => ({
            ...data,
            employee_id: data.employee_id === '' ? null : Number(data.employee_id),
            effective_from: data.effective_from === '' ? null : data.effective_from,
            basic: typedAmount(data.basic),
            fixed_allowance: typedAmount(data.fixed_allowance),
            variable_allowance: typedAmount(data.variable_allowance),
        })).post(payrollRoutes.salaries, {
            preserveScroll: true,
            onSuccess: () => choose(undefined),
        });
    }

    return { form, choose, record };
}

/** The day of the month a period is cut off; empty is the calendar month. */
export function useCutoff(tenant: string, day: number | null) {
    const form = useForm({ tenant, cutoff_day: day?.toString() ?? '' });

    function save() {
        form.transform((data) => ({
            ...data,
            cutoff_day: data.cutoff_day === '' ? null : Number(data.cutoff_day),
        })).put(payrollRoutes.settings, { preserveScroll: true });
    }

    return { form, save };
}

/** What happens to one period: composing it, locking it, handing it over, and taking it back. */
/** Sends the hand-overs that were never sent to the accounting system, on a person's say. */
export function useUnsentDeliveries(tenant: string) {
    const form = useForm({ tenant });

    return {
        form,
        send: () => form.post(payrollRoutes.unsentDeliveries, { preserveScroll: true }),
    };
}

export function useCutoffActions(tenant: string, period: string) {
    const preview = useForm({ tenant, month: period });
    const compose = () => preview.post(payrollRoutes.cutoffs, { preserveScroll: true });

    const locking = useForm({ tenant });
    const lock = () => locking.post(payrollRoutes.lock(period), { preserveScroll: true });

    const handing = useForm({ tenant });
    const handOver = () => handing.post(payrollRoutes.handover(period), { preserveScroll: true });

    const acknowledgement = useForm({
        tenant,
        reference: '',
        received_total: '',
    });
    function acknowledge() {
        acknowledgement
            .transform((data) => ({
                ...data,
                received_total: typedAmount(data.received_total),
            }))
            .post(payrollRoutes.acknowledgement(period), {
                preserveScroll: true,
                onSuccess: () => acknowledgement.reset(),
            });
    }

    const reopening = useForm({ tenant, reason: '' });
    const reopens = ref(false);
    function reopen() {
        reopening.post(payrollRoutes.reopening(period), {
            preserveScroll: true,
            onSuccess: () => {
                reopening.reset();
                reopens.value = false;
            },
        });
    }

    return {
        preview,
        compose,
        locking,
        lock,
        handing,
        handOver,
        acknowledgement,
        acknowledge,
        reopening,
        reopens,
        reopen,
    };
}

/** Seeing to an exception: moving or waiving a failed installment, or dismissing a mismatch. */
export function useException(tenant: string) {
    const form = useForm({ tenant, decision: '', note: '' });
    const deciding = ref<{
        id: number;
        decision: 'postpone' | 'waive' | 'dismiss';
    } | null>(null);

    function decide() {
        if (!deciding.value) return;
        form.transform((data) => ({
            ...data,
            decision: deciding.value?.decision ?? '',
        })).put(payrollRoutes.exception(deciding.value.id), {
            preserveScroll: true,
            onSuccess: () => {
                form.reset();
                deciding.value = null;
            },
        });
    }

    return { form, deciding, decide };
}

/** The year the withholding data is read for. */
export function chooseYear(year: string) {
    router.get(payrollRoutes.withholdingPage, { year }, { preserveState: true, preserveScroll: true, replace: true });
}
