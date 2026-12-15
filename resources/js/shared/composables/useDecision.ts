import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

/** Approving or rejecting one request, with a note when there is something to say. */
export function useDecision(tenant: string) {
    const form = useForm({ tenant, approved: true, level: 1, note: '' });
    /** Which request is being decided, so that only its buttons wait. */
    const deciding = ref<string | null>(null);
    const notes = ref<Record<string, string>>({});

    function decide(address: string, approved: boolean, level = 1) {
        deciding.value = address;
        form.approved = approved;
        form.level = level;
        form.note = notes.value[address] ?? '';
        form.put(address, {
            preserveScroll: true,
            onFinish: () => {
                deciding.value = null;
            },
        });
    }

    return { form, deciding, notes, decide };
}
