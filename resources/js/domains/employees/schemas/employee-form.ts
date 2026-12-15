/** The shape of the form that adds or changes an employee. The server holds the rules. */
import type { Employee, EmployeeStatus, Gender } from '../types';

/** The fields in the order the page shows them. */
export const employeeFieldOrder = [
    'employee_number',
    'full_name',
    'email',
    'phone',
    'birth_date',
    'gender',
    'address',
    'department',
    'position',
    'hire_date',
    'status',
    'employment_type',
    'contract_end',
    'reason',
    'effective_date',
] as const;

/** What the form starts with. `employee` is `null` on the page that adds one. */
export function employeeFormValues(tenant: string, employee: Employee | null) {
    return {
        tenant,
        employee_number: employee?.employee_number ?? '',
        full_name: employee?.full_name ?? '',
        email: employee?.email ?? '',
        phone: employee?.phone ?? '',
        birth_date: employee?.birth_date ?? '',
        gender: (employee?.gender ?? '') as Gender | '',
        department: employee?.department ?? '',
        position: employee?.position ?? '',
        hire_date: employee?.hire_date ?? '',
        status: employee?.status ?? ('active' as EmployeeStatus),
        address: employee?.address ?? '',
        // Only a new record takes these two.
        employment_type: '',
        contract_end: '',
        // Why a kept record changes, and from which day; empty means today.
        reason: '',
        effective_date: '',
    };
}

export function firstInvalidField(errors: Partial<Record<string, string>>) {
    return employeeFieldOrder.find((name) => errors[name]);
}

/** A choice needs a value, so "left empty" has one of its own. */
export const NO_GENDER = 'none';

export function genderValue(choice: unknown): Gender | '' {
    return choice === NO_GENDER ? '' : (choice as Gender);
}
