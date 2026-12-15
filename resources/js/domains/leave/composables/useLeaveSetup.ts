import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { leaveRoutes } from '../api/routes';
import type { LeaveType } from '../types';

/** The types of leave and the days granted. */
export function useLeaveSetup(tenant: string) {
    /** What is being written: an id, `'new'`, or nothing. */
    const editing = ref<number | 'new' | null>(null);
    const form = useForm({
        tenant,
        name: '',
        paid: true,
        has_balance: false,
        half_day: false,
        max_days: '',
        default_days: '0',
        accrual: 'manual',
        /** `''` starts with this period, `'next'` with the one after. */
        starts: '',
        carry_max: '',
        carry_expiry_month: '',
        min_service_months: '0',
        needs_attachment: false,
        employment_types: [] as string[],
    });

    function start(kind?: LeaveType) {
        form.clearErrors();
        form.name = kind?.name ?? '';
        form.paid = kind?.paid ?? true;
        form.has_balance = kind?.has_balance ?? false;
        form.half_day = kind?.half_day ?? false;
        form.max_days = kind?.max_days?.toString() ?? '';
        form.default_days = kind?.default_days.toString() ?? '0';
        form.accrual = kind?.accrual ?? 'manual';
        form.starts = '';
        form.carry_max = kind?.carry_max?.toString() ?? '';
        form.carry_expiry_month = kind?.carry_expiry_month?.toString() ?? '';
        form.min_service_months = kind?.min_service_months.toString() ?? '0';
        form.needs_attachment = kind?.needs_attachment ?? false;
        form.employment_types = [...(kind?.employment_types ?? [])];
        editing.value = kind?.id ?? 'new';
    }

    function save() {
        const options = { preserveScroll: true, onSuccess: () => (editing.value = null) };
        form.transform(({ starts, ...rest }) => ({ ...rest, from_next: starts === 'next' }));
        if (typeof editing.value === 'number') {
            form.put(leaveRoutes.type(editing.value), options);
        } else {
            form.post(leaveRoutes.types, options);
        }
    }

    const removal = useForm({ tenant });
    const archiving = ref<number | null>(null);

    function archive(id: number) {
        removal.delete(leaveRoutes.type(id), {
            preserveScroll: true,
            onFinish: () => {
                archiving.value = null;
            },
        });
    }

    const defaults = useForm({ tenant });
    function useDefaults() {
        defaults.post(leaveRoutes.defaultTypes, { preserveScroll: true });
    }

    const grant = useForm({ tenant, leave_type_id: '', employee_ids: [] as number[], days: '', note: '' });
    function give() {
        // People write one and a half as 1,5.
        grant
            .transform((data) => ({ ...data, days: data.days.replace(',', '.') }))
            .post(leaveRoutes.grants, {
                preserveScroll: true,
                onSuccess: () => grant.reset('employee_ids', 'days', 'note'),
            });
    }

    return { editing, form, start, save, removal, archiving, archive, defaults, useDefaults, grant, give };
}
