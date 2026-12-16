/** Where the integration pages and their requests go. Keep in step with `src/routes/web.rs`. */
export const integrationsRoutes = {
    accounting: '/integrations/accounting',
    test: '/integrations/accounting/test',
    receipts: '/integrations/receipts',
    deliveries: '/integrations/deliveries',
    resend: (id: number) => `/integrations/deliveries/${id}/resend`,
};
