/** What HR reads back about leave. */
import { describe, expect, it } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import LeaveReportPanel from '../components/LeaveReportPanel.vue';

async function show(report: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(LeaveReportPanel, { report } as never) }));

    return html.replace(/<!--.*?-->|<[^>]*>/g, ' ');
}

describe('the leave report', () => {
    const empty = { year: 2026, balances: [], used: [], waiting: [] };

    it('says so when there is nothing to report', async () => {
        const page = await show(empty);

        expect(page).toContain('Tidak ada pengajuan yang menunggu');
        expect(page).toContain('Belum ada cuti disetujui tahun 2026');
        expect(page).toContain('Belum ada saldo');
    });

    it('shows what was lost and how long a request has waited', async () => {
        const page = await show({
            ...empty,
            balances: [{ name: 'Sari Dewi', type: 'Cuti tahunan', balance: 8.5, expired: 3 }],
            used: [{ type: 'Cuti tahunan', days: 4.5, requests: 2 }],
            waiting: [{ name: 'Budi Santoso', type: 'Cuti besar', starts_on: '2027-01-04', waited_days: 6 }],
        });

        expect(page).toContain('8,5');
        expect(page).toContain('4,5 hari');
        expect(page).toContain('2 pengajuan');
        expect(page).toContain('Menunggu 6 hari');
    });
});
