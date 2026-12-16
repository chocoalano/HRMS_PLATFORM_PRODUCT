/** Where the statutory pages and their requests go. Keep in step with `src/routes/web.rs`. */
export const statutoryRoutes = {
    rates: '/statutory/rates',
    rateTables: '/statutory/rate-tables',
    defaultRates: '/statutory/default-rates',
    settings: '/statutory/settings',
    employees: '/statutory/employees',
    employee: (id: number) => `/statutory/employees/${id}`,
    holidays: '/statutory/holidays',
    holiday: (id: number) => `/statutory/holidays/${id}`,
};
