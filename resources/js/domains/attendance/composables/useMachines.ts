import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { attendanceRoutes } from '../api/routes';

/** Machines, the PINs they know people by, and the logs they export. */
export function useMachines(tenant: string) {
    const machine = useForm({ tenant, name: '', site_id: '' });
    function add() {
        machine.post(attendanceRoutes.machines, { preserveScroll: true, onSuccess: () => machine.reset() });
    }

    const removal = useForm({ tenant });
    const removing = ref<number | null>(null);
    function remove(id: number) {
        removal.delete(attendanceRoutes.machine(id), {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    const pin = useForm({ tenant, employee_id: '', pin: '' });
    function savePin() {
        if (!pin.employee_id) {
            pin.setError('employee_id', 'Pilih karyawannya.');

            return;
        }
        pin.put(attendanceRoutes.machinePin(Number(pin.employee_id)), {
            preserveScroll: true,
            onSuccess: () => pin.reset(),
        });
    }
    function clearPin(employee: number) {
        pin.employee_id = String(employee);
        pin.pin = '';
        savePin();
    }

    const log = useForm({ tenant, site_id: '', file: null as File | null });
    function upload() {
        log.post(attendanceRoutes.machineLogs, { preserveScroll: true, onSuccess: () => log.reset('file') });
    }

    return { machine, add, removal, removing, remove, pin, savePin, clearPin, log, upload };
}
