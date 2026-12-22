import type { ReportSection } from '../types/report';

/** Where the reports and the retention settings go. Keep in step with `src/routes/web.rs`. */
export const reportRoutes = {
    page: '/ats/reports',
    file: (section: ReportSection, from: string, to: string) => `/ats/report-files/${section}?from=${from}&to=${to}`,
    costs: '/ats/source-costs',
    cost: (id: number) => `/ats/source-costs/${id}`,
    retention: '/ats/retention-settings',
};
