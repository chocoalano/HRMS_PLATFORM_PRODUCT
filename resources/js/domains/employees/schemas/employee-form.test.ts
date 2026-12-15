import { describe, expect, it } from 'vite-plus/test';

import type { Employee } from '../types';
import { employeeFormValues, firstInvalidField, genderValue, NO_GENDER } from './employee-form';

const employee: Employee = {
    id: 7,
    employee_number: 'E-007',
    full_name: 'Sari Dewi',
    email: null,
    phone: '0812',
    birth_date: '1990-08-17',
    gender: 'female',
    department: null,
    position: null,
    hire_date: null,
    status: 'inactive',
    address: null,
    user_id: null,
    created_at: '',
    updated_at: '',
};

describe('employee form', () => {
    it('starts a new employee empty and active', () => {
        const values = employeeFormValues('tenant-1', null);

        expect(values.tenant).toBe('tenant-1');
        expect(values.status).toBe('active');
        expect(values.employee_number).toBe('');
        expect(values.gender).toBe('');
    });

    it('fills in what is stored and nothing the server would refuse to take', () => {
        const values = employeeFormValues('tenant-1', employee);

        expect(values).toEqual({
            tenant: 'tenant-1',
            employee_number: 'E-007',
            full_name: 'Sari Dewi',
            email: '',
            phone: '0812',
            birth_date: '1990-08-17',
            gender: 'female',
            department: '',
            position: '',
            hire_date: '',
            status: 'inactive',
            address: '',
            employment_type: '',
            contract_end: '',
            reason: '',
            effective_date: '',
        });
    });

    it('points at the first wrong field in the order of the page', () => {
        expect(firstInvalidField({ status: 'x', address: 'y', email: 'z' })).toBe('email');
        expect(firstInvalidField({})).toBeUndefined();
    });

    it('sends no gender for the choice that leaves it empty', () => {
        expect(genderValue(NO_GENDER)).toBe('');
        expect(genderValue('male')).toBe('male');
    });
});
