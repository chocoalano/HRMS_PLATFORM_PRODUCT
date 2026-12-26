/** What a subscription asks of its secret and its patterns, as the server will judge them. */
import { describe, expect, it } from 'vite-plus/test';

import type { CatalogEvent, SecretRules } from '../types';
import {
    classesOf,
    matchesPattern,
    patternChoices,
    secretProblem,
    secretValue,
    subscriptionProblems,
} from './subscription';

const rules: SecretRules = {
    env_prefix: 'HRMS_INTEGRATION_',
    min_length: 24,
    max_length: 200,
    max_patterns: 20,
    max_subscriptions: 20,
};

const events: CatalogEvent[] = [
    { name: 'hrms.employee.created.v1', description: 'Karyawan dibuat', class: 'operational', deprecated: null },
    { name: 'hrms.employee.updated.v1', description: 'Karyawan diubah', class: 'operational', deprecated: null },
    { name: 'hrms.payroll.locked.v1', description: 'Periode dikunci', class: 'financial', deprecated: null },
    { name: 'hrms.timeoff.requested.v1', description: 'Cuti diajukan', class: 'personal', deprecated: null },
];

const withReplaced: CatalogEvent[] = [
    ...events,
    {
        name: 'hrms.payroll.cutoff_reopened.v1',
        description: 'Periode dibuka kembali',
        class: 'financial',
        deprecated: 'Usang; diganti .v2',
    },
    {
        name: 'hrms.payroll.cutoff_reopened.v2',
        description: 'Periode dibuka kembali',
        class: 'financial',
        deprecated: null,
    },
];

describe('an event that a newer version replaces', () => {
    it('is not asked for by a pattern of everything or of its domain, only by its own name', () => {
        const old = 'hrms.payroll.cutoff_reopened.v1';
        expect(matchesPattern('*', old, true)).toBe(false);
        expect(matchesPattern('hrms.payroll.*', old, true)).toBe(false);
        expect(matchesPattern(old, old, true)).toBe(true);
        expect(matchesPattern('hrms.payroll.*', 'hrms.payroll.cutoff_reopened.v2', false)).toBe(true);
    });

    it('is not counted among the events of its domain', () => {
        expect(patternChoices(withReplaced).find((choice) => choice.domain === 'payroll')?.count).toBe(2);
    });

    it('does not make a pattern of its domain carry its class by itself', () => {
        const only: CatalogEvent[] = [withReplaced[4]!];
        expect(classesOf(['hrms.payroll.*'], only)).toEqual([]);
        expect(classesOf(['hrms.payroll.cutoff_reopened.v1'], only)).toEqual(['financial']);
    });
});

describe('the secret that signs a subscription', () => {
    it('is sent as it was typed, or as a reference to a variable', () => {
        expect(secretValue('sealed', '  rahasia-yang-cukup-panjang-1  ')).toBe('rahasia-yang-cukup-panjang-1');
        expect(secretValue('env', ' HRMS_INTEGRATION_ERP ')).toBe('env:HRMS_INTEGRATION_ERP');
    });

    it('needs enough characters when it is sealed, and says how many', () => {
        expect(secretProblem('sealed', '', rules)).toBe('Isi rahasianya.');
        expect(secretProblem('sealed', 'pendek', rules)).toBe('Rahasia paling sedikit 24 karakter.');
        expect(secretProblem('sealed', 'x'.repeat(201), rules)).toBe('Rahasia paling banyak 200 karakter.');
        expect(secretProblem('sealed', 'x'.repeat(24), rules)).toBeNull();
    });

    it('names a variable of the integration prefix, never one of the application', () => {
        expect(secretProblem('env', '', rules)).toBe('Isi nama variabelnya.');
        expect(secretProblem('env', 'APP_KEY', rules)).toBe('Nama variabel harus berawalan HRMS_INTEGRATION_.');
        expect(secretProblem('env', 'HRMS_INTEGRATION_', rules)).toBe(
            'Tambahkan nama setelah awalan HRMS_INTEGRATION_.',
        );
        expect(secretProblem('env', 'HRMS_INTEGRATION_erp', rules)).toBe(
            'Pakai huruf besar, angka, dan garis bawah saja.',
        );
        expect(secretProblem('env', 'HRMS_INTEGRATION_ERP_2', rules)).toBeNull();
    });
});

describe('the patterns of a subscription', () => {
    it('match as the server matches them: all, one name, or the actions of one domain', () => {
        expect(matchesPattern('*', 'hrms.payroll.locked.v1')).toBe(true);
        expect(matchesPattern('hrms.employee.created.v1', 'hrms.employee.created.v1')).toBe(true);
        expect(matchesPattern('hrms.employee.created.v1', 'hrms.employee.updated.v1')).toBe(false);
        expect(matchesPattern('hrms.employee.*', 'hrms.employee.updated.v1')).toBe(true);
        expect(matchesPattern('hrms.employee.*', 'hrms.payroll.locked.v1')).toBe(false);
        expect(matchesPattern('hrms.employee.*', 'hrms.employee.a.b.v1')).toBe(false);
    });

    it('offer one choice for each domain of the catalog', () => {
        expect(patternChoices(events)).toEqual([
            { pattern: 'hrms.employee.*', domain: 'employee', count: 2 },
            { pattern: 'hrms.payroll.*', domain: 'payroll', count: 1 },
            { pattern: 'hrms.timeoff.*', domain: 'timeoff', count: 1 },
        ]);
    });

    it('say which classes of data would leave, so that a person is warned before they save', () => {
        expect(classesOf(['hrms.employee.*'], events)).toEqual(['operational']);
        expect(classesOf(['hrms.payroll.*', 'hrms.timeoff.requested.v1'], events)).toEqual(['financial', 'personal']);
        expect(classesOf(['*'], events)).toEqual(['financial', 'operational', 'personal']);
        expect(classesOf([], events)).toEqual([]);
    });
});

describe('a subscription before it is sent', () => {
    const valid = {
        name: 'Gudang data',
        url: 'https://penerima.example.test/hook',
        patterns: ['hrms.employee.*'],
        confirmed: false,
    };

    it('has a name, an address and at least one pattern', () => {
        expect(subscriptionProblems(valid, rules)).toEqual({});
        expect(subscriptionProblems({ ...valid, name: '  ' }, rules).name).toBe('Isi nama langganan.');
        expect(subscriptionProblems({ ...valid, url: '' }, rules).url).toBe('Isi alamat penerima.');
        expect(subscriptionProblems({ ...valid, patterns: [] }, rules).patterns).toBe(
            'Pilih paling sedikit satu pola event.',
        );
    });

    it('needs everything to be agreed to in words when it asks for everything', () => {
        const everything = { ...valid, patterns: ['*'] };

        expect(subscriptionProblems(everything, rules).everything).toContain('Setujui dulu');
        expect(subscriptionProblems({ ...everything, confirmed: true }, rules)).toEqual({});
    });

    it('holds no more patterns than the server takes', () => {
        const many = Array.from({ length: 21 }, (_, number) => `hrms.employee.created.v${number + 1}`);

        expect(subscriptionProblems({ ...valid, patterns: many }, rules).patterns).toBe('Paling banyak 20 pola.');
    });
});
