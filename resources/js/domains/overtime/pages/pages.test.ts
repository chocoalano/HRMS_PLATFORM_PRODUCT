/** The overtime hours HR reads back for a month. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import OvertimeSummary from '../components/OvertimeSummary.vue';

vi.mock('@inertiajs/vue3', () => ({ router: { get: vi.fn() } }));

async function show(summary: Record<string, unknown>) {
    const html = await renderToString(
        createSSRApp({ render: () => h(OvertimeSummary, { month: '2026-12', summary } as never) }),
    );

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ');
}

describe('the overtime summary', () => {
    const empty = { people: [], departments: [], unasked: [] };

    it('says so when nobody worked overtime', async () => {
        const page = await show(empty);

        expect(page).toContain('Belum ada lembur yang dibayar pada bulan ini');
        expect(page).toContain('Tidak ada kerja di luar shift yang belum diajukan');
    });

    it('adds the hours up and lists the work nobody asked for', async () => {
        const page = await show({
            people: [{ name: 'Sari Dewi', department: 'Gudang', minutes: 150, multiplied_hours: 4.5 }],
            departments: [{ department: 'Gudang', minutes: 150, multiplied_hours: 4.5 }],
            unasked: [{ name: 'Budi Santoso', date: '2026-12-02', minutes: 45 }],
        });

        expect(page).toContain('Sari Dewi');
        expect(page).toContain('2 jam 30 menit');
        expect(page).toContain('4,5');
        expect(page).toContain('Budi Santoso');
        expect(page).toContain('45 menit');
    });
});
