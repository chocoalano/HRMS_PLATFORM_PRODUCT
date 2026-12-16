/** Where the offer forms go. Keep in step with `src/routes/web.rs`. */
export const offerRoutes = {
    create: (application: number) => `/ats/applications/${application}/offers`,
    offer: (id: number) => `/ats/offers/${id}`,
    submission: (id: number) => `/ats/offers/${id}/submission`,
    dispatch: (id: number) => `/ats/offers/${id}/dispatch`,
    response: (id: number) => `/ats/offers/${id}/response`,
    withdrawal: (id: number) => `/ats/offers/${id}/withdrawal`,
    letter: (id: number) => `/ats/offers/${id}/letter`,
};
