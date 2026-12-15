import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { attendanceRoutes } from '../api/routes';
import type { Shift } from '../types';

/** Adding, correcting and archiving the shift templates. */
export function useShifts(tenant: string) {
    /** What is being written: an id, `'new'`, or nothing. */
    const editing = ref<number | 'new' | null>(null);
    const form = useForm({
        tenant,
        code: '',
        name: '',
        starts: '',
        ends: '',
        break_minutes: '60',
        tolerance_minutes: '10',
    });

    function start(shift?: Shift) {
        form.clearErrors();
        form.code = shift?.code ?? '';
        form.name = shift?.name ?? '';
        form.starts = shift?.starts ?? '';
        form.ends = shift?.ends ?? '';
        form.break_minutes = shift?.break_minutes.toString() ?? '60';
        form.tolerance_minutes = shift?.tolerance_minutes.toString() ?? '10';
        editing.value = shift?.id ?? 'new';
    }

    function save() {
        const options = { preserveScroll: true, onSuccess: () => (editing.value = null) };
        if (typeof editing.value === 'number') {
            form.put(attendanceRoutes.shift(editing.value), options);
        } else {
            form.post(attendanceRoutes.shifts, options);
        }
    }

    const removal = useForm({ tenant });
    const archiving = ref<number | null>(null);

    function archive(id: number) {
        removal.delete(attendanceRoutes.shift(id), {
            preserveScroll: true,
            onFinish: () => {
                archiving.value = null;
            },
        });
    }

    return { editing, form, start, save, removal, archiving, archive };
}
