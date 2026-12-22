import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { lmsRoutes } from '../api/lms';

export function useCourseForm(tenant: string) {
    const form = useForm({
        tenant,
        title: '',
        description: '',
        mandatory: false,
        due_days: '',
        client_key: '',
    });
    const editing = ref(false);
    const problem = ref('');

    function open() {
        form.reset();
        form.clearErrors();
        problem.value = '';
        form.client_key = Math.random().toString(36).slice(2) + Date.now().toString(36);
        editing.value = true;
    }

    function save() {
        problem.value = form.title.trim() ? '' : 'Isi judul kursusnya.';
        if (problem.value) return;
        form.transform((data) => ({
            ...data,
            due_days: data.due_days === '' ? null : data.due_days,
        })).post(lmsRoutes.courses, { onSuccess: () => (editing.value = false) });
    }

    return { form, editing, problem, open, save };
}
