/** Where conversion and onboarding pages and their forms go. Keep in step with `src/routes/web.rs`. */
export const onboardingRoutes = {
    conversion: (application: number) => `/ats/applications/${application}/conversion`,
    board: '/ats/onboarding',
    employee: (conversion: number) => `/ats/onboarding/${conversion}`,
    activation: (conversion: number) => `/ats/onboarding/${conversion}/activation`,
    invitation: (conversion: number) => `/ats/onboarding/${conversion}/invitation`,
    tasks: '/ats/onboarding-tasks',
    owner: (task: number) => `/ats/onboarding-tasks/${task}/owner`,
    completion: (task: number) => `/ats/onboarding-tasks/${task}/completion`,
    evidence: (task: number) => `/ats/onboarding-tasks/${task}/evidence`,
    templates: '/ats/onboarding-templates',
    template: (id: number) => `/ats/onboarding-templates/${id}`,
};
