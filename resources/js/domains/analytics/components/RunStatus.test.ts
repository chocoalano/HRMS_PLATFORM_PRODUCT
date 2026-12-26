/** How a run says where it stands. */
import { describe, expect, it } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import RunStatus from './RunStatus.vue';

async function render(props: InstanceType<typeof RunStatus>['$props']) {
    const html = await renderToString(createSSRApp({ render: () => h(RunStatus, props) }));

    return html.replace(/<!--.*?-->/g, '');
}

describe('a run’s status', () => {
    it.each([
        ['queued', 'Menunggu antrean'],
        ['running', 'Sedang berjalan'],
        ['succeeded', 'Selesai'],
        ['failed', 'Gagal'],
        ['expired', 'Berkas kedaluwarsa'],
        ['cancelled', 'Dibatalkan'],
    ] as const)('names %s in words', async (status, word) => {
        expect(await render({ status })).toContain(word);
    });

    it('is announced as it changes, and says it is still working while it waits', async () => {
        const waiting = await render({ status: 'queued', polling: true });
        const done = await render({ status: 'succeeded', polling: false });

        expect(waiting).toContain('role="status"');
        expect(waiting).toContain('aria-busy="true"');
        expect(done).toContain('aria-busy="false"');
    });

    it('says why a run failed, in the words the server gave', async () => {
        const html = await render({ status: 'failed', error: 'Anda tidak berhak menjalankan laporan ini.' });

        expect(html).toContain('Anda tidak berhak menjalankan laporan ini.');
    });
});
