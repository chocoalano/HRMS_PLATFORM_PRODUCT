import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { attendanceRoutes } from '../api/routes';
import type { Kiosk } from '../types';

/** Kiosks, their tokens, and whose face each compares against. */
export function useKiosks(tenant: string) {
    const kiosk = useForm({ tenant, name: '', site_id: '', face_policy: 'photo' });
    function add() {
        kiosk.post(attendanceRoutes.kiosks, { preserveScroll: true, onSuccess: () => kiosk.reset() });
    }

    const settings = useForm({ tenant, name: '', face_policy: 'photo' });
    const editing = ref<number | null>(null);
    function edit(one: Kiosk) {
        settings.clearErrors();
        settings.name = one.name;
        settings.face_policy = one.face_policy;
        editing.value = one.id;
    }
    function saveSettings() {
        if (editing.value === null) {
            return;
        }
        settings.put(attendanceRoutes.kiosk(editing.value), {
            preserveScroll: true,
            onSuccess: () => {
                editing.value = null;
            },
        });
    }

    const renewal = useForm({ tenant });
    const renewing = ref<number | null>(null);
    function renew(id: number) {
        renewal.post(attendanceRoutes.kioskToken(id), {
            preserveScroll: true,
            onFinish: () => {
                renewing.value = null;
            },
        });
    }

    const removal = useForm({ tenant });
    const removing = ref<number | null>(null);
    function remove(id: number) {
        removal.delete(attendanceRoutes.kiosk(id), {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    return { kiosk, add, settings, editing, edit, saveSettings, renewal, renewing, renew, removal, removing, remove };
}

/** A face kept to compare punches against, with the consent of the person it belongs to. */
export function useFaces(tenant: string) {
    const face = useForm({ tenant, employee_id: '', photo: null as File | null, consent: false });
    function enroll() {
        if (!face.employee_id) {
            face.setError('employee_id', 'Pilih karyawannya.');

            return;
        }
        face.post(attendanceRoutes.faces, { preserveScroll: true, onSuccess: () => face.reset() });
    }

    const removal = useForm({ tenant });
    const removing = ref<number | null>(null);
    function remove(employee: number) {
        removal.delete(attendanceRoutes.face(employee), {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    return { face, enroll, removal, removing, remove };
}
