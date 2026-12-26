/** What the builder may offer, what a report is classed as, and what a person is told of a filter. */
import { describe, expect, it } from 'vite-plus/test';

import type { Dataset, Export, ReportFilter, ReportSpec } from '../types';
import { canDownload, classOfSpec, columnsOf, exportRule, outOfScope, sanitize } from './report';

const roster: Dataset = {
    key: 'employees.roster',
    fields: [
        { name: 'number', kind: 'text', class: 'confidential' },
        { name: 'name', kind: 'text', class: 'confidential' },
        { name: 'department', kind: 'text', class: 'internal' },
        { name: 'branch_id', kind: 'int', class: 'internal' },
        { name: 'joined_on', kind: 'date', class: 'confidential' },
    ],
};
const payroll: Dataset = {
    key: 'payroll.person_figures',
    fields: [
        { name: 'number', kind: 'text', class: 'confidential' },
        { name: 'gross', kind: 'money', class: 'sensitive' },
    ],
};
const spec = (parts: Partial<ReportSpec> = {}): ReportSpec => ({
    dataset: 'employees.roster',
    fields: [],
    filters: [],
    group_by: [],
    aggregates: [],
    order_by: [],
    retain_days: null,
    ...parts,
});
const is = (field: string, value: number): ReportFilter => ({ op: 'is', field, value: { type: 'int', value } });

describe('what the builder offers', () => {
    it('keeps only what the dataset lists, and says what it dropped', () => {
        const kept = sanitize(
            spec({
                fields: ['number', 'nik', 'employee_id'],
                filters: [is('branch_id', 2), is('tenant_id', 1)],
                group_by: ['npwp'],
                aggregates: [{ function: 'sum', field: 'base_salary' }, { function: 'count' }],
                order_by: [{ field: 'count', direction: 'desc' }],
            }),
            [roster, payroll],
        );

        expect(kept.spec.fields).toEqual(['number']);
        expect(kept.spec.filters).toEqual([is('branch_id', 2)]);
        expect(kept.spec.group_by).toEqual([]);
        expect(kept.spec.aggregates).toEqual([{ function: 'count' }]);
        expect(kept.dropped.sort()).toEqual(['base_salary', 'employee_id', 'nik', 'npwp', 'tenant_id']);
    });

    it('offers nothing of a dataset it was not given', () => {
        const kept = sanitize(spec({ dataset: 'secret.table', fields: ['number'] }), [roster]);

        expect(kept.spec.fields).toEqual([]);
        expect(kept.dropped).toContain('secret.table');
    });
});

describe('what a report is classed as', () => {
    it('is the most sensitive field it selects, groups, adds up or filters by', () => {
        expect(classOfSpec(spec({ fields: ['department'] }), [roster])).toBe('internal');
        expect(classOfSpec(spec({ fields: ['department', 'name'] }), [roster])).toBe('confidential');
        expect(classOfSpec(spec({ fields: ['department'], filters: [is('branch_id', 1)] }), [roster])).toBe('internal');
        expect(
            classOfSpec(
                spec({
                    dataset: 'payroll.person_figures',
                    group_by: ['number'],
                    aggregates: [{ function: 'sum', field: 'gross' }],
                }),
                [payroll],
            ),
        ).toBe('sensitive');
        // A filter on a sensitive field tells of it, as a field does.
        expect(
            classOfSpec(
                spec({
                    dataset: 'payroll.person_figures',
                    fields: ['number'],
                    filters: [
                        {
                            op: 'between',
                            field: 'gross',
                            from: { type: 'money', value: 1 },
                            to: { type: 'money', value: 2 },
                        },
                    ],
                }),
                [payroll],
            ),
        ).toBe('sensitive');
    });

    it('names the columns it makes, in order', () => {
        expect(columnsOf(spec({ fields: ['number', 'name'] }))).toEqual(['number', 'name']);
        expect(
            columnsOf(
                spec({
                    group_by: ['department'],
                    aggregates: [{ function: 'count' }, { function: 'sum', field: 'gross' }],
                }),
            ),
        ).toEqual(['department', 'count', 'sum_gross']);
    });
});

describe('a filter outside the view', () => {
    const branches = { audience: 'branches' as const, branches: [2, 3] };

    it('is told, for a branch the grant does not name', () => {
        expect(outOfScope([is('branch_id', 5)], branches)).toEqual([0]);
        expect(outOfScope([is('branch_id', 2), is('branch_id', 9)], branches)).toEqual([1]);
        expect(
            outOfScope(
                [
                    {
                        op: 'in',
                        field: 'branch_id',
                        values: [
                            { type: 'int', value: 2 },
                            { type: 'int', value: 7 },
                        ],
                    },
                ],
                branches,
            ),
        ).toEqual([0]);
    });

    it('is not told when the filter is inside the view, is on another field, or the view is the company', () => {
        expect(outOfScope([is('branch_id', 3)], branches)).toEqual([]);
        expect(
            outOfScope([{ op: 'is', field: 'department', value: { type: 'text', value: 'Keuangan' } }], branches),
        ).toEqual([]);
        expect(outOfScope([is('branch_id', 5)], { audience: 'company', branches: [] })).toEqual([]);
    });
});

describe('what an export asks', () => {
    it('is the table of the classes', () => {
        expect(exportRule('internal', false)).toMatchObject({ purpose: false, approval: false });
        expect(exportRule('internal', true)).toMatchObject({ purpose: false, approval: false });
        expect(exportRule('confidential', false)).toMatchObject({ purpose: true, approval: false });
        expect(exportRule('confidential', true)).toMatchObject({ purpose: true, approval: true });
        expect(exportRule('sensitive', false)).toMatchObject({ purpose: true, approval: true });
    });
});

describe('the button to take a file', () => {
    const now = Date.parse('2026-12-14T10:00:00Z');
    const grant = (parts: Partial<Export>): Export => ({
        id: 7,
        report_id: 'r',
        run_id: 'u',
        status: 'approved',
        class: 'sensitive',
        format: 'csv',
        purpose: 'Rapat',
        expires_at: '2026-12-15T09:00:00Z',
        downloads_left: 1,
        created_at: '2026-12-14T09:00:00Z',
        ...parts,
    });

    it('is there while the grant is good', () => {
        expect(canDownload(grant({}), now)).toBe(true);
    });

    it('goes when the time is up, even if the page was drawn before', () => {
        expect(canDownload(grant({ expires_at: '2026-12-14T09:59:59Z' }), now)).toBe(false);
        expect(canDownload(grant({ expires_at: null }), now)).toBe(false);
    });

    it('goes when the grant is not approved or nothing is left to take', () => {
        for (const status of ['pending', 'rejected', 'revoked', 'expired', 'spent'] as const) {
            expect(canDownload(grant({ status }), now)).toBe(false);
        }
        expect(canDownload(grant({ downloads_left: 0 }), now)).toBe(false);
    });
});
