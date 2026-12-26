import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { integrationsRoutes } from '../api/routes';
import type { DeadLetter, DeadLetterSource } from '../types';

export const BULK_MAX = 100;
export const REASON_MAX = 500;

type Asking = { kind: 'resend' | 'discard'; letter: DeadLetter };

/** What is done with the items of the queue: nothing until the person has been asked, and a reason to set one aside. */
export function useDeadLetterActions(tenant: string) {
    const form = useForm({ tenant, reason: '', items: [] as number[] });
    const asking = ref<Asking | null>(null);
    const reason = ref('');
    const problems = ref<{ reason?: string }>({});
    const bulkProblem = ref<string | null>(null);

    function ask(kind: Asking['kind'], letter: DeadLetter) {
        reason.value = '';
        problems.value = {};
        asking.value = { kind, letter };
    }

    function resend() {
        const current = asking.value;
        if (current?.kind !== 'resend') return;
        form.transform(() => ({ tenant })).post(
            integrationsRoutes.deadLetterResend(current.letter.source, current.letter.id),
            {
                preserveScroll: true,
                onFinish: () => (asking.value = null),
            },
        );
    }

    function discard() {
        const current = asking.value;
        if (current?.kind !== 'discard') return;
        const typed = reason.value.trim();
        const problem =
            typed === ''
                ? 'Isi alasan membuangnya.'
                : typed.length > REASON_MAX
                  ? `Alasan paling banyak ${REASON_MAX} karakter.`
                  : null;
        problems.value = problem ? { reason: problem } : {};
        if (problem) return;
        form.transform(() => ({ tenant, reason: typed })).delete(
            integrationsRoutes.deadLetter(current.letter.source, current.letter.id),
            {
                preserveScroll: true,
                // A refusal stays beside the field, with the reason as it was typed.
                onSuccess: () => {
                    asking.value = null;
                    reason.value = '';
                },
            },
        );
    }

    function resendMany(source: DeadLetterSource, items: number[], done?: () => void) {
        bulkProblem.value =
            items.length === 0
                ? 'Pilih butir yang akan dikirim ulang.'
                : items.length > BULK_MAX
                  ? `Paling banyak ${BULK_MAX} butir sekali kirim.`
                  : null;
        if (bulkProblem.value) return;
        form.transform(() => ({ tenant, items })).post(integrationsRoutes.deadLetterResends(source), {
            preserveScroll: true,
            onSuccess: done,
        });
    }

    return { form, asking, reason, problems, bulkProblem, ask, resend, discard, resendMany };
}
