/** What a reconciliation found, in the three groups a list falls into. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { ReconciliationDetail } from '../types';
import ReconciliationResult from './ReconciliationResult.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        usePage: () => ({ props: { appName: 'Acme' } }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({ ...initial, errors: {}, processing: false, post: vi.fn(), transform: vi.fn() }),
    };
});

const run = (parts: Partial<ReconciliationDetail> = {}): ReconciliationDetail => ({
    id: 9,
    kind: 'list',
    subscription: 'Gudang data',
    window_from: '2026-12-01T00:00:00Z',
    window_to: '2026-12-15T00:00:00Z',
    published: 10,
    received: 11,
    matched: 8,
    missing: 2,
    unknown: 1,
    duplicates: 3,
    orphans: 0,
    recreated: 0,
    redelivered: 0,
    redelivered_at: null,
    created_at: '2026-12-14T05:00:00Z',
    can_redeliver: true,
    missing_ids: ['6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11', '7a1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c12'],
    missing_total: 2,
    unknown_ids: ['8b1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c13'],
    unknown_total: 1,
    ...parts,
});

async function render(detail: ReconciliationDetail, props: Record<string, unknown> = {}) {
    const html = await renderToString(
        createSSRApp({ render: () => h(ReconciliationResult, { tenant: 't-1', run: detail, ...props }) }),
    );

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('the result of a list', () => {
    it('falls into three groups: lacking at the receiver, unknown to the application, and both', async () => {
        const page = await render(run());

        expect(page.text).toContain('Kurang di penerima');
        expect(page.text).toContain('Tak dikenal di Acme');
        expect(page.text).toContain('Cocok di kedua pihak');
        expect(page.text).toContain('Acme seharusnya mengirim 10 event');
        expect(page.text).not.toContain('HRMS');
        expect(page.html).toContain('data-tour="hasil"');
    });

    it('counts each, and says how many ids were listed more than once', async () => {
        const page = await render(run());

        expect(page.text).toContain('2 ID event');
        expect(page.text).toContain('8 ID event');
        expect(page.text).toContain('3 ID tercatat lebih dari sekali di daftar.');
    });

    it('lists the ids of what the receiver lacks and what the application does not know', async () => {
        const page = await render(run());

        expect(page.text).toContain('6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11');
        expect(page.text).toContain('8b1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c13');
    });

    it('says that what is unknown is reported and not changed', async () => {
        const page = await render(run());

        expect(page.text).toContain('dilaporkan saja');
    });

    it('says how many more ids there are when only some are listed', async () => {
        const page = await render(run({ missing_total: 450 }));

        expect(page.text).toContain('Menampilkan 2 dari 450');
    });

    it('offers to send again what the receiver lacks, once', async () => {
        const open = await render(run());
        const done = await render(
            run({ can_redeliver: false, redelivered: 2, redelivered_at: '2026-12-14T06:00:00Z' }),
        );

        expect(open.text).toContain('Kirim ulang yang kurang');
        expect(done.text).not.toContain('Kirim ulang yang kurang');
        expect(done.text).toContain('Sudah dikirim ulang');
    });
});

describe('the result of a run that needs no list', () => {
    it('says how many deliveries were never made and how many were made now', async () => {
        const page = await render(
            run({
                kind: 'internal',
                subscription: null,
                received: null,
                orphans: 4,
                recreated: 4,
                can_redeliver: false,
            }),
        );

        expect(page.text).toContain('Pemeriksaan internal');
        expect(page.text).toContain('4 pengiriman yang belum pernah dibuat');
        expect(page.text).not.toContain('Tak dikenal di Acme');
    });
});
