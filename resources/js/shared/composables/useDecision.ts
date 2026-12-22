import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { typedRupiah } from '@/shared/lib/format';

/** Approving or rejecting one request, with a note when there is something to say. */
export function useDecision(tenant: string) {
    const form = useForm({ tenant, approved: true, level: 1, note: '', approved_amount: '' });
    /** Which request is being decided, so that only its buttons wait. */
    const deciding = ref<string | null>(null);
    const notes = ref<Record<string, string>>({});
    /** What each approver of a sum chose to agree to; left empty, the request is agreed to as it stands. */
    const amounts = ref<Record<string, string>>({});
    /** The request whose last answer was refused, so that the reason is shown under that request and no other. */
    const refusedAt = ref<string | null>(null);

    /** Why the last answer to this request was refused, when it was. */
    function refusalFor(address: string): string | undefined {
        if (refusedAt.value !== address) return undefined;
        const errors = form.errors as Record<string, string | undefined>;

        return errors.decision ?? errors.approved_amount ?? errors.note;
    }

    function decide(address: string, approved: boolean, level = 1) {
        deciding.value = address;
        refusedAt.value = null;
        form.approved = approved;
        form.level = level;
        form.note = notes.value[address] ?? '';
        form.approved_amount = approved ? typedRupiah((amounts.value[address] ?? '').trim()) : '';
        // A sum that was not given is not sent, so that the request keeps what it is worth now.
        form.transform(({ approved_amount, ...data }) =>
            approved_amount === '' ? data : { ...data, approved_amount },
        ).put(address, {
            preserveScroll: true,
            onError: () => {
                refusedAt.value = address;
            },
            onFinish: () => {
                deciding.value = null;
            },
        });
    }

    return { form, deciding, notes, amounts, decide, refusalFor };
}
