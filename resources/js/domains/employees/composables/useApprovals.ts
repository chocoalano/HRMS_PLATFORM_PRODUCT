import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

/** Deciding what someone else asked for. `key` says which item is being decided. */
export function useApprovals(tenant: string) {
    const decision = useForm({ tenant, decision: '', note: '' });
    /** The item whose decision is on its way, or whose refusal is shown. */
    const deciding = ref<string | null>(null);
    const notes = ref<Record<string, string>>({});

    function decide(key: string, address: string, choice: 'approve' | 'reject') {
        deciding.value = key;
        decision.clearErrors();
        decision.decision = choice;
        decision.note = notes.value[key] ?? '';
        decision.put(address, { preserveScroll: true });
    }

    return { decision, deciding, notes, decide };
}
