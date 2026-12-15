import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { employeeRoutes } from '../api/routes';

/** Adding a paper to an employee's record, and removing one. */
export function useDocumentActions(tenant: string, id: () => number) {
    const uploading = ref(false);
    const upload = useForm({ tenant, kind: 'ktp', expires_on: '', file: null as File | null });

    function choose(file: File | null) {
        upload.file = file;
    }

    function send() {
        upload.post(employeeRoutes.documents(id()), {
            preserveScroll: true,
            forceFormData: true,
            onSuccess: () => {
                upload.file = null;
                upload.expires_on = '';
                uploading.value = false;
            },
        });
    }

    const removal = useForm({ tenant });
    const removing = ref<number | null>(null);

    function remove(document: number) {
        removal.delete(employeeRoutes.document(id(), document), {
            preserveScroll: true,
            onFinish: () => {
                removing.value = null;
            },
        });
    }

    return { uploading, upload, choose, send, removal, removing, remove };
}
