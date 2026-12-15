import { router } from '@inertiajs/vue3';
import { reactive } from 'vue';

import { attendanceRoutes } from '../api/routes';
import type { ReportFilters } from '../types';

/** What the report is narrowed to; every change asks the server again. */
export function useReportFilters(current: ReportFilters) {
    const filters = reactive({
        date: current.date,
        month: current.month,
        site: current.site?.toString() ?? '',
        department: current.department ?? '',
    });

    function query(): Record<string, string> {
        return Object.fromEntries(Object.entries(filters).filter(([, value]) => value !== ''));
    }

    function apply(change: Partial<typeof filters>) {
        Object.assign(filters, change);
        router.get(attendanceRoutes.reports, query(), { preserveState: true, preserveScroll: true, replace: true });
    }

    /** The address of the workbook for what is on screen. */
    function recapAddress() {
        return attendanceRoutes.recap(new URLSearchParams(query()).toString());
    }

    return { filters, apply, recapAddress };
}
