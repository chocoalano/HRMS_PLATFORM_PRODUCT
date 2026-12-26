import { useForm } from '@inertiajs/vue3';
import { reactive, ref } from 'vue';

import { addDays, todayInZone } from '@/shared/lib/format';
import { analyticsRoutes } from '../api/routes';
import type { ReportFilter, ReportSpec } from '../types';

/** Saving a report: a new one, or the next version of the one at hand. */
export function useReportForm(tenant: string, report?: string) {
    const form = useForm({ tenant, name: '', spec: null as ReportSpec | null });

    function save(payload: { name: string; spec: ReportSpec }, onDone?: () => void) {
        form.transform(() => ({ tenant, ...payload }));
        const visit = { preserveScroll: true, onSuccess: onDone };
        if (report) form.put(analyticsRoutes.report(report), visit);
        else form.post(analyticsRoutes.reports, visit);
    }

    return { form, save };
}

/** The first day of the month the clock of the company is in, and today: what a run reads unless told otherwise. */
export function thisMonth(now = new Date()): { from: string; to: string } {
    const today = todayInZone(now);

    return { from: `${today.slice(0, 8)}01`, to: today };
}

/** Asking for a preview or a run of a report, narrowed by the days and the filters of the person's choosing. */
export function useRunForm(tenant: string, report: string) {
    const period = reactive(thisMonth());
    const filters = ref<ReportFilter[]>([]);
    const form = useForm({ tenant, purpose: '' });

    function send(address: string) {
        form.transform((data) => ({
            tenant: data.tenant,
            period: { from: period.from, to: period.to },
            filters: filters.value,
            purpose: data.purpose.trim() || undefined,
        })).post(address, { preserveScroll: true });
    }

    return {
        period,
        filters,
        form,
        preview: () => send(analyticsRoutes.previews(report)),
        run: () => send(analyticsRoutes.runs(report)),
        /** A year back at most: a run reads no more than 366 days. */
        earliest: () => addDays(period.to, -365),
    };
}

/** Sharing a report with everyone who may look, or taking it back. */
export function useShare(tenant: string, report: string) {
    const form = useForm({ tenant, visibility: 'shared' });

    return {
        form,
        share: (visibility: 'private' | 'shared') =>
            form
                .transform((data) => ({ ...data, visibility }))
                .put(analyticsRoutes.visibility(report), {
                    preserveScroll: true,
                }),
    };
}

/** Putting a report away. */
export function useArchive(tenant: string, report: string) {
    const form = useForm({ tenant });

    return { form, archive: (onFinish: () => void) => form.delete(analyticsRoutes.report(report), { onFinish }) };
}
