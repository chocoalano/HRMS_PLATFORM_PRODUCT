/** Where the overtime page and its requests go. Keep in step with `src/routes/web.rs`. */
export const overtimeRoutes = {
    mine: '/overtime',
    requests: '/overtime/requests',
    request: (id: number) => `/overtime/requests/${id}`,
    rules: '/overtime/rules',
};
