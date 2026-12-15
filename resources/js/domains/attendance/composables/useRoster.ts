import { useForm } from '@inertiajs/vue3';

import { attendanceRoutes } from '../api/routes';

/** Filling days for several people, copying last week, and clearing one entry. */
export function useRoster(tenant: string, week: string, end: string) {
    const form = useForm({
        tenant,
        employee_ids: [] as number[],
        from: week,
        to: end,
        weekdays: [1, 2, 3, 4, 5] as number[],
        shift: '',
        split: false,
    });

    function toggleDay(day: number, on: boolean | 'indeterminate') {
        form.weekdays =
            on === true ? [...form.weekdays, day].sort((a, b) => a - b) : form.weekdays.filter((one) => one !== day);
    }

    function fill() {
        form.post(attendanceRoutes.roster, {
            preserveScroll: true,
            onSuccess: () => {
                form.employee_ids = [];
            },
        });
    }

    const copy = useForm({ tenant, week, employee_ids: [] as number[] });

    function copyLastWeek(everyone: number[]) {
        copy.employee_ids = form.employee_ids.length ? form.employee_ids : everyone;
        copy.post(attendanceRoutes.rosterCopies, { preserveScroll: true });
    }

    const removal = useForm({ tenant });

    function remove(entry: number) {
        removal.delete(attendanceRoutes.rosterEntry(entry), { preserveScroll: true });
    }

    return { form, toggleDay, fill, copy, copyLastWeek, removal, remove };
}
