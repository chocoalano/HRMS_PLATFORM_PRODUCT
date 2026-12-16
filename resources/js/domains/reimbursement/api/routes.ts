/** Where the reimbursement page and its forms go. Keep in step with `src/routes/web.rs`. */
export const reimbursementRoutes = {
    page: '/reimbursements',
    claims: '/reimbursements/claims',
    receiptReadings: '/reimbursements/receipt-readings',
    claim: (id: number) => `/reimbursements/claims/${id}`,
    receipt: (id: number) => `/reimbursements/receipts/${id}`,
    payment: (id: number) => `/reimbursements/payments/${id}`,
    categories: '/reimbursements/categories',
    category: (id: number) => `/reimbursements/categories/${id}`,
};
