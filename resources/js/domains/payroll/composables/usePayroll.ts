import { router, useForm } from '@inertiajs/vue3';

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
        })).post(payrollRoutes.salaries, { preserveScroll: true, onSuccess: () => choose(undefined) });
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
