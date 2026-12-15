import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { organizationRoutes } from '../api/routes';
import type { Department, Position } from '../types';

/** Adding, correcting and archiving departments and positions. */
export function useStructureActions(tenant: string) {
    /** What is being written: an id, `'new'`, or nothing. */
    const department = ref<number | 'new' | null>(null);
    const position = ref<number | 'new' | null>(null);
    const departmentForm = useForm({ tenant, code: '', name: '', parent_id: '', head_employee_id: '' });
    const positionForm = useForm({ tenant, code: '', title: '', level: '1', department_id: '', quota: '' });

    function startDepartment(existing?: Department) {
        departmentForm.clearErrors();
        departmentForm.code = existing?.code ?? '';
        departmentForm.name = existing?.name ?? '';
        departmentForm.parent_id = existing?.parent_id?.toString() ?? '';
        departmentForm.head_employee_id = existing?.head_employee_id?.toString() ?? '';
        department.value = existing?.id ?? 'new';
    }

    function saveDepartment() {
        const options = { preserveScroll: true, onSuccess: () => (department.value = null) };
        if (typeof department.value === 'number') {
            departmentForm.put(organizationRoutes.department(department.value), options);
        } else {
            departmentForm.post(organizationRoutes.departments, options);
        }
    }

    function startPosition(existing?: Position) {
        positionForm.clearErrors();
        positionForm.code = existing?.code ?? '';
        positionForm.title = existing?.title ?? '';
        positionForm.level = existing?.level.toString() ?? '1';
        positionForm.department_id = existing?.department_id?.toString() ?? '';
        positionForm.quota = existing?.quota?.toString() ?? '';
        position.value = existing?.id ?? 'new';
    }

    function savePosition() {
        const options = { preserveScroll: true, onSuccess: () => (position.value = null) };
        if (typeof position.value === 'number') {
            positionForm.put(organizationRoutes.position(position.value), options);
        } else {
            positionForm.post(organizationRoutes.positions, options);
        }
    }

    const removal = useForm({ tenant });
    const removing = ref<string | null>(null);

    function archive(address: string) {
        removal.delete(address, {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    return {
        department,
        departmentForm,
        startDepartment,
        saveDepartment,
        position,
        positionForm,
        startPosition,
        savePosition,
        removal,
        removing,
        archive,
    };
}
