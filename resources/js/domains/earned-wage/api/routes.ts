/** Where the earned wage pages and their requests go. Keep in step with `src/routes/web.rs`. */
export const earnedWageRoutes = {
    page: '/earned-wage',
    consents: '/earned-wage/consents',
    withdrawals: '/earned-wage/withdrawals',
    withdrawal: (id: number) => `/earned-wage/withdrawals/${id}`,
    refresh: (id: number) => `/earned-wage/withdrawals/${id}/refresh`,
    confirmation: (id: number) => `/earned-wage/withdrawals/${id}/confirmations`,
    closure: (id: number) => `/earned-wage/withdrawals/${id}/closures`,
    settings: '/earned-wage/settings',
    exceptions: '/earned-wage/exceptions',
    exposure: '/earned-wage/exposure',
    exposureExport: '/earned-wage/exposure/export',
};
