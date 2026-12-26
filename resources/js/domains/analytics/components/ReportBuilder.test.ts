/** What the builder offers a person who composes a report, and what it says of each field. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { Dataset, Reach, ReportSpec } from '../types';
import ReportBuilder from './ReportBuilder.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent } = await import('vue');

    return { Head: defineComponent({ setup: () => () => null }), usePage: () => ({ flash: {}, props: {} }) };
});

const roster: Dataset = {
    key: 'employees.roster',
    fields: [
        { name: 'number', kind: 'text', class: 'confidential' },
        { name: 'name', kind: 'text', class: 'confidential' },
        { name: 'department', kind: 'text', class: 'internal' },
        { name: 'branch_id', kind: 'int', class: 'internal' },
    ],
};
const payroll: Dataset = {
    key: 'payroll.person_figures',
    fields: [
        { name: 'number', kind: 'text', class: 'confidential' },
        { name: 'gross', kind: 'money', class: 'sensitive' },
    ],
};
const company: Reach = { audience: 'company', branches: [] };

async function render(component: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(component, props) }));

    return html.replace(/<!--.*?-->/g, '');
}

const spec = (parts: Partial<ReportSpec>): ReportSpec => ({
    dataset: 'employees.roster',
    fields: ['number', 'name'],
    filters: [],
    group_by: [],
    aggregates: [],
    order_by: [],
    retain_days: null,
    ...parts,
});

describe('the report builder', () => {
    it('offers only the fields of the dataset it was given, each with how sensitive it is', async () => {
        const html = await render(ReportBuilder, {
            datasets: [roster, payroll],
            reach: company,
            initial: { name: '', spec: spec({ fields: [] }) },
            errors: {},
            processing: false,
        });

        for (const label of ['Nomor karyawan', 'Nama', 'Departemen']) {
            expect(html).toContain(label);
        }
        // Another dataset's money is not offered until that dataset is chosen.
        expect(html).not.toContain('Gaji kotor');
        // Nothing the allowlist does not list, whatever the table holds.
        for (const hidden of ['NIK', 'NPWP', 'BPJS', 'Rekening', 'Gaji pokok', 'employee_id', 'tenant_id']) {
            expect(html).not.toContain(hidden);
        }
        expect(html).toContain('Rahasia');
        expect(html).toContain('Internal');
        expect(html).not.toContain('Sensitif');
    });

    it('shows the badge of the class the report comes to', async () => {
        const confidential = await render(ReportBuilder, {
            datasets: [roster, payroll],
            reach: company,
            initial: { name: 'Daftar', spec: spec({ fields: ['number', 'name'] }) },
            errors: {},
            processing: false,
        });
        const sensitive = await render(ReportBuilder, {
            datasets: [roster, payroll],
            reach: company,
            initial: { name: 'Gaji', spec: spec({ dataset: 'payroll.person_figures', fields: ['number', 'gross'] }) },
            errors: {},
            processing: false,
        });

        expect(confidential).toMatch(/Kelas laporan[^]*Rahasia/);
        expect(sensitive).toMatch(/Kelas laporan[^]*Sensitif/);
        expect(sensitive).toContain('Gaji kotor');
    });

    it('drops what a saved report names that is no longer offered, and says so', async () => {
        const html = await render(ReportBuilder, {
            datasets: [roster],
            reach: company,
            initial: { name: 'Lama', spec: spec({ fields: ['number', 'nik'] }) },
            errors: {},
            processing: false,
        });

        expect(html).toContain('tidak lagi tersedia');
        expect(html).toContain('nik');
        expect(html).not.toMatch(/id="field-nik"/);
    });

    it('says what the server refused, beside the field', async () => {
        const html = await render(ReportBuilder, {
            datasets: [roster],
            reach: company,
            initial: { name: '', spec: spec({ fields: [] }) },
            errors: { name: 'Isi nama laporan.', spec: 'Pilih sedikitnya satu bidang.' },
            processing: false,
        });

        expect(html).toContain('Isi nama laporan.');
        expect(html).toContain('Pilih sedikitnya satu bidang.');
    });
});
