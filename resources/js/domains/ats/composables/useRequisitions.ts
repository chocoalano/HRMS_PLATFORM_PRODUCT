import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { requisitionRoutes } from '../api/requisitions';
import { draftOf, draftProblems, newKey, payloadOf } from '../schemas/requisition';
import type { Draft, Requisition } from '../types/requisition';

/** Writing a new request, or rewriting a draft. */
export function useRequisitionForm(tenant: string, today: string, found?: Requisition) {
    const form = useForm({ tenant, client_key: newKey(), ...draftOf(found) });
    const problems = ref<Partial<Record<keyof Draft, string>>>({});

    /** The field's message: what was seen before sending, or what the server answered. */
    function errorOf(field: keyof Draft): string | undefined {
        return problems.value[field] ?? (form.errors as Record<string, string | undefined>)[field];
    }

    /** Back to what the record holds, for a dialog that is opened again. */
    function start(latest?: Requisition) {
        Object.assign(form, { client_key: newKey(), ...draftOf(latest) });
        problems.value = {};
        form.clearErrors();
    }

    function save(done: () => void) {
        problems.value = draftProblems(form, today);
        if (Object.keys(problems.value).length) return;
        const options = { preserveScroll: true, onSuccess: done };
        form.transform((data) => ({ tenant: data.tenant, client_key: data.client_key, ...payloadOf(data) }));
        if (found) form.put(requisitionRoutes.requisition(found.id), options);
        else form.post(requisitionRoutes.page, options);
    }

    return { form, errorOf, start, save };
}

/** Sending a draft, and moving a request on: open, hold, resume, close, cancel, or fewer people. */
export function useRequisitionActions(tenant: string) {
    const submission = useForm({ tenant });
    const status = useForm({ tenant, action: '', reason: '', headcount: '' });
    /** The dialog that waits for a yes. */
    const asking = ref<string | null>(null);

    function submit(id: number) {
        status.clearErrors();
        submission.post(requisitionRoutes.submission(id), {
            preserveScroll: true,
            onFinish: () => {
                asking.value = null;
            },
        });
    }

    function move(id: number, action: string) {
        submission.clearErrors();
        status.action = action;
        status
            .transform(({ reason, headcount, ...data }) => ({
                ...data,
                ...(action === 'close' ? { reason } : {}),
                ...(action === 'headcount' ? { headcount } : {}),
            }))
            .post(requisitionRoutes.status(id), {
                preserveScroll: true,
                // A refusal keeps the dialog open, with what was typed and why it was not taken.
                onSuccess: () => {
                    asking.value = null;
                    status.reset('reason', 'headcount');
                },
            });
    }

    /** Why the last move was refused, when it was. */
    function refusal(): string | undefined {
        const moved = status.errors as Record<string, string | undefined>;
        const sent = submission.errors as Record<string, string | undefined>;

        return moved.action ?? sent.action ?? sent.target_date ?? moved.headcount ?? moved.reason;
    }

    return { submission, status, asking, submit, move, refusal };
}
