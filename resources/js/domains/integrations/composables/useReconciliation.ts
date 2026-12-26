import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { integrationsRoutes } from '../api/routes';
import { reconciliationProblems } from '../schemas/reconciliation';
import type { ReconciliationKind, ReconciliationLimits } from '../types';

type Problems = Partial<Record<'subscription' | 'from' | 'to' | 'file', string>>;

/** The days that a reconciliation reads start with this month, as a report's do. */
export function useReconciliationForm(tenant: string, today: string, limits: ReconciliationLimits) {
    const form = useForm({
        tenant,
        subscription: '',
        from: `${today.slice(0, 8)}01`,
        to: today,
        file: null as File | null,
    });
    const problems = ref<Problems>({});

    /** Without a list, nothing but the days is sent; with one, the file goes as a form. */
    function run(kind: ReconciliationKind) {
        problems.value = reconciliationProblems(
            { kind, subscription: form.subscription, from: form.from, to: form.to, file: form.file },
            limits,
        );
        if (Object.keys(problems.value).length > 0) return;
        const list = kind === 'list';
        form.transform((data) => ({
            tenant: data.tenant,
            kind,
            ...(list ? { subscription: data.subscription } : {}),
            from: data.from,
            to: data.to,
            ...(list ? { file: data.file } : {}),
        })).post(integrationsRoutes.reconciliation, {
            preserveScroll: true,
            forceFormData: list,
            onSuccess: () => form.reset('file'),
        });
    }

    return { form, problems, run };
}

/** Sending again what the receiver lacked, once for a run. */
export function useRedelivery(tenant: string) {
    const form = useForm({ tenant });

    return { form, send: (run: number) => form.post(integrationsRoutes.redelivery(run), { preserveScroll: true }) };
}
