import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { attendanceRoutes } from '../api/routes';

/** The official holidays and the working week. */
export function useHolidays(tenant: string) {
    const form = useForm({ tenant, day: '', name: '' });
    function add() {
        form.post(attendanceRoutes.holidays, { preserveScroll: true, onSuccess: () => form.reset() });
    }

    const removal = useForm({ tenant });
    const removing = ref<number | null>(null);
    function remove(id: number) {
        removal.delete(attendanceRoutes.holiday(id), {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    const week = useForm({ tenant, week_days: 5 });
    function saveWeek(days: string) {
        week.week_days = Number(days);
        week.put(attendanceRoutes.workWeek, { preserveScroll: true });
    }

    return { form, add, removal, removing, remove, week, saveWeek };
}
