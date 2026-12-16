import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { attendanceRoutes } from '../api/routes';
import type { Machine } from '../types';

/** Machines and the PINs they know people by. */
export function useMachines(tenant: string) {
    const device = { serial_number: '', allowed_networks: '', reads_status: false };
    const machine = useForm({ tenant, name: '', site_id: '', ...device });
    function add() {
        machine.post(attendanceRoutes.machines, { preserveScroll: true, onSuccess: () => machine.reset() });
    }

    const settings = useForm({ tenant, ...device });
    const editing = ref<number | null>(null);
    function edit(one: Machine) {
        settings.clearErrors();
        settings.serial_number = one.serial_number ?? '';
        settings.allowed_networks = one.allowed_networks;
        settings.reads_status = one.reads_status;
        editing.value = one.id;
    }
    function saveSettings() {
        if (editing.value === null) {
            return;
        }
        settings.put(attendanceRoutes.machine(editing.value), {
            preserveScroll: true,
            onSuccess: () => {
                editing.value = null;
            },
        });
    }

    const resending = useForm({ tenant });
    function resend(id: number) {
        resending.post(attendanceRoutes.machineResend(id), { preserveScroll: true });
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

    return {
        machine,
        add,
        settings,
        editing,
        edit,
        saveSettings,
        resending,
        resend,
        removal,
        removing,
        remove,
        pin,
        savePin,
        clearPin,
    };
}
