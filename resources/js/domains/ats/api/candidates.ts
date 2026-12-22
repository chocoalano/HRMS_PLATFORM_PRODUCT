/** Where the candidate pages and their forms go. Keep in step with `src/routes/web.rs`. */
export const candidateRoutes = {
    page: '/ats/candidates',
    /** A search is sent in a body, so that nobody's email or number lands in an address or a log. */
    searches: '/ats/candidate-searches',
    imports: '/ats/candidate-imports',
    importTemplate: '/ats/candidate-imports/template',
    candidate: (id: number) => `/ats/candidates/${id}`,
    cv: (id: number) => `/ats/candidates/${id}/cv`,
    consents: (id: number) => `/ats/candidates/${id}/consents`,
    evidence: (id: number, consent: number) => `/ats/candidates/${id}/consents/${consent}/evidence`,
    talentPool: (id: number) => `/ats/candidates/${id}/talent-pool`,
    merges: (id: number) => `/ats/candidates/${id}/merges`,
    sharedCv: (id: number) => `/ats/candidates/${id}/shared-cv`,
    dataRequests: (id: number) => `/ats/candidates/${id}/data-requests`,
    dataRequest: (id: number, request: number) => `/ats/candidates/${id}/data-requests/${request}`,
};
