/** Where the pipeline and interview pages and their forms go. Keep in step with `src/routes/web.rs`. */
export const pipelineRoutes = {
    board: (requisition: number) => `/ats/pipelines/${requisition}`,
    stages: (requisition: number) => `/ats/pipelines/${requisition}/stages`,
    stage: (requisition: number, stage: number) => `/ats/pipelines/${requisition}/stages/${stage}`,
    stageOrder: (requisition: number) => `/ats/pipelines/${requisition}/stage-order`,
    applications: '/ats/applications',
    application: (id: number) => `/ats/applications/${id}`,
    moves: (id: number) => `/ats/applications/${id}/moves`,
    withdrawals: (id: number) => `/ats/applications/${id}/withdrawals`,
    interviews: (application: number) => `/ats/applications/${application}/interviews`,
    interview: (id: number) => `/ats/interviews/${id}`,
    sharedCv: (application: number) => `/ats/applications/${application}/shared-cv`,
    calendar: (id: number) => `/ats/interviews/${id}/calendar`,
    scorecard: (interview: number) => `/ats/interviews/${interview}/scorecard`,
    myInterviews: '/ats/my-interviews',
    talentPool: '/ats/talent-pool',
};
