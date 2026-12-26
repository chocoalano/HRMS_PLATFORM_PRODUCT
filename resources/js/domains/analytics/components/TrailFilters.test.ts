/** The form that narrows the trail. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { emptyFilters } from '../schemas/audit';
import type { TrailFilters } from '../types';
import TrailFiltersForm from './TrailFilters.vue';

vi.mock('@inertiajs/vue3', () => ({ router: { get: vi.fn() } }));

const categories = [
    { value: 'change', label: 'Perubahan' },
    { value: 'export', label: 'Ekspor' },
];
const actions = [
    { value: 'employee.updated', label: 'Data karyawan diubah', category: 'change' },
    { value: 'employee.exported', label: 'Data karyawan diekspor', category: 'export' },
];

async function render(filters: Partial<TrailFilters> = {}) {
    const html = await renderToString(
        createSSRApp({
            render: () => h(TrailFiltersForm, { filters: { ...emptyFilters(), ...filters }, categories, actions }),
        }),
    );

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('the filter of the trail', () => {
    it('asks for each thing the trail can be narrowed by', async () => {
        const page = await render();

        for (const label of ['Pelaku', 'Kategori', 'Aksi', 'Objek', 'Dari tanggal', 'Sampai tanggal', 'ID korelasi']) {
            expect(page.text, label).toContain(label);
        }
        expect(page.text).toContain('Terapkan');
        expect(page.html).toContain('data-tour="saring"');
    });

    it('shows the filter that is in force', async () => {
        const page = await render({ category: 'export', actor: 'sub-1', correlation_id: 'c-9', object: 'employee:7' });

        expect(page.text).toContain('Ekspor');
        expect(page.html).toContain('value="sub-1"');
        expect(page.html).toContain('value="c-9"');
        expect(page.html).toContain('value="employee:7"');
    });

    it('offers to clear it only when there is one', async () => {
        expect((await render()).text).not.toContain('Atur ulang');
        expect((await render({ category: 'export' })).text).toContain('Atur ulang');
    });
});
