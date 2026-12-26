/** A filter only narrows what a person's view reaches; one outside it is told so and shows nothing. */
import { describe, expect, it } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { OfferedField, ReportFilter } from '../types';
import FilterEditor from './FilterEditor.vue';

const fields: OfferedField[] = [
    { name: 'branch_id', kind: 'int', class: 'internal' },
    { name: 'department', kind: 'text', class: 'internal' },
];

async function render(filters: ReportFilter[], reach: { audience: 'company' | 'branches'; branches: number[] }) {
    const html = await renderToString(
        createSSRApp({ render: () => h(FilterEditor, { fields, modelValue: filters, reach }) }),
    );

    return html.replace(/<!--.*?-->/g, '');
}

const branch = (value: number): ReportFilter => ({ op: 'is', field: 'branch_id', value: { type: 'int', value } });

describe('the filters of a report', () => {
    it('tell a branch holder that another branch is outside their view, and give no data', async () => {
        const html = await render([branch(9)], { audience: 'branches', branches: [2] });

        expect(html).toContain('di luar lingkup Anda');
        expect(html).toContain('hasilnya kosong');
    });

    it('say nothing of a filter inside the view, or to someone who sees the company', async () => {
        expect(await render([branch(2)], { audience: 'branches', branches: [2] })).not.toContain(
            'di luar lingkup Anda',
        );
        expect(await render([branch(9)], { audience: 'company', branches: [] })).not.toContain('di luar lingkup Anda');
    });

    it('offer to add one when there is none', async () => {
        const html = await render([], { audience: 'company', branches: [] });

        expect(html).toContain('Tambah filter');
        expect(html).toContain('Belum ada filter');
    });
});
