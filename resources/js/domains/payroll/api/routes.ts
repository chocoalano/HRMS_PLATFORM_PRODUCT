/** Where the payroll page and its requests go. Keep in step with `src/routes/web.rs`. */
export const payrollRoutes = {
    page: '/payroll',
    export: (month: string) => `/payroll/export?month=${encodeURIComponent(month)}`,
    salaries: '/payroll/salaries',
    settings: '/payroll/settings',
};
