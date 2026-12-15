import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { employeeRoutes } from '../api/routes';
import type { DocumentTemplate, LetterKind } from '../types';

/** Writing, correcting and removing the letters documents are made from. */
export function useTemplateActions(tenant: string) {
    /** The template being written: its id, `'new'`, or nothing. */
    const editing = ref<number | 'new' | null>(null);
    const form = useForm({ tenant, name: '', kind: 'contract' as LetterKind, body: '' });

    function start(template?: DocumentTemplate) {
        form.clearErrors();
        form.name = template?.name ?? '';
        form.kind = template?.kind ?? 'contract';
        form.body = template?.body ?? '';
        editing.value = template?.id ?? 'new';
    }

    function save() {
        const options = { preserveScroll: true, onSuccess: () => (editing.value = null) };
        if (typeof editing.value === 'number') {
            form.put(employeeRoutes.documentTemplate(editing.value), options);
        } else {
            form.post(employeeRoutes.documentTemplates, options);
        }
    }

    const removal = useForm({ tenant });
    const removing = ref<number | null>(null);

    function remove(template: number) {
        removal.delete(employeeRoutes.documentTemplate(template), {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    return { editing, form, start, save, removal, removing, remove };
}
