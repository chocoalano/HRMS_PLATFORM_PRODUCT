/** What the rest of the application may use of the employees domain, besides its pages. */
export { employeeRoutes } from './api/routes';
export { default as EmployeeStats } from './components/EmployeeStats.vue';
export { accessLabels, employmentTypeLabels, endingTypes, genderLabels } from './schemas/labels';
export type { AccessState, EmploymentType, Gender, StatusCounts } from './types';
