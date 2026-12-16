/** Where the cash advance page and its forms go. Keep in step with `src/routes/web.rs`. */
export const cashAdvanceRoutes = {
    page: '/cash-advances',
    requests: '/cash-advances/requests',
    request: (id: number) => `/cash-advances/requests/${id}`,
    disbursement: (id: number) => `/cash-advances/disbursements/${id}`,
    settlement: (id: number) => `/cash-advances/settlements/${id}`,
    postponement: (id: number) => `/cash-advances/postponements/${id}`,
    waiver: (id: number) => `/cash-advances/waivers/${id}`,
    policy: '/cash-advances/policy',
};
