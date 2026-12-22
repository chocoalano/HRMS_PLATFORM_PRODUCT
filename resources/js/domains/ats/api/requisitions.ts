/** Where the requisition pages and their forms go. Keep in step with `src/routes/web.rs`. */
export const requisitionRoutes = {
    page: '/ats/requisitions',
    requisition: (id: number) => `/ats/requisitions/${id}`,
    submission: (id: number) => `/ats/requisitions/${id}/submission`,
    decision: (id: number) => `/ats/requisition-decisions/${id}`,
    status: (id: number) => `/ats/requisition-status/${id}`,
    posts: (id: number) => `/ats/requisitions/${id}/channel-posts`,
    post: (id: number, post: number) => `/ats/requisitions/${id}/channel-posts/${post}`,
    closures: (id: number) => `/ats/requisitions/${id}/closures`,
};
