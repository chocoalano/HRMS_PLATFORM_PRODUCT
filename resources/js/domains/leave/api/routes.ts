/** Where the leave pages and their requests go. Keep in step with `src/routes/web.rs`. */
export const leaveRoutes = {
    mine: '/time-off',
    calendar: '/time-off/calendar',
    requests: '/time-off/requests',
    request: (id: number) => `/time-off/requests/${id}`,
    attachment: (id: number) => `/time-off/requests/${id}/attachment`,
    admin: '/time-off/admin',
    types: '/time-off/types',
    type: (id: number) => `/time-off/types/${id}`,
    defaultTypes: '/time-off/default-types',
    grants: '/time-off/grants',
    collectiveDays: '/time-off/collective-days',
    collectiveDay: (id: number) => `/time-off/collective-days/${id}`,
};
