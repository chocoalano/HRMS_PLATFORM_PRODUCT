/** The queue of what failed: where each item came from, why it is there, and what may be done with it. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { DeadLetter } from '../types';
import DeadLetterTable from './DeadLetterTable.vue';

vi.mock('@inertiajs/vue3', () => ({ Link: { render: () => null } }));

const letter = (parts: Partial<DeadLetter> = {}): DeadLetter => ({
    source: 'webhook',
    id: 12,
    event: 'hrms.employee.created.v1',
    reference: '6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11',
    target: 'Gudang data',
    attempts: 6,
    error: 'Penerima menjawab HTTP 500',
    failed_at: '2026-12-14T05:00:00Z',
    ...parts,
});

async function render(letters: DeadLetter[], props: Record<string, unknown> = {}) {
    const html = await renderToString(
        createSSRApp({ render: () => h(DeadLetterTable, { letters, selected: [], ...props }) }),
    );

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('an item of the queue of what failed', () => {
    it('says where it came from and why it is there', async () => {
        const page = await render([letter()]);

        expect(page.text).toContain('Webhook keluar');
        expect(page.text).toContain('hrms.employee.created.v1');
        expect(page.text).toContain('Gudang data');
        expect(page.text).toContain('Penerima menjawab HTTP 500');
        expect(page.text).toContain('6 percobaan');
        expect(page.text).toContain('6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11');
    });

    it('names each of the five sources in words', async () => {
        const sources = ['outbox', 'webhook', 'accounting', 'inbox', 'notification'] as const;
        const page = await render(sources.map((source, id) => letter({ source, id: id + 1 })));

        for (const label of [
            'Outbox platform',
            'Webhook keluar',
            'Kiriman akuntansi',
            'Webhook masuk',
            'Email notifikasi',
        ]) {
            expect(page.text, label).toContain(label);
        }
    });

    it('says when there is no reason on record, instead of leaving a blank', async () => {
        const page = await render([letter({ error: null })]);

        expect(page.text).toContain('Alasan tidak tercatat');
    });

    it('can be sent again or set aside, each by its own button', async () => {
        const page = await render([letter()]);

        expect(page.text).toContain('Kirim ulang');
        expect(page.text).toContain('Buang');
    });

    it('has no body to show: only what the queue knows of it', async () => {
        const page = await render([letter()]);

        expect(page.text).not.toContain('payload');
        expect(page.text).not.toContain('[disembunyikan]');
    });

    it('can be picked with others, and sent again together', async () => {
        const page = await render([letter(), letter({ id: 13 })], { selected: [12] });

        expect(page.text).toContain('1 dipilih');
        expect(page.text).toContain('Kirim ulang yang dipilih');
        expect(page.html).toContain('aria-label="Pilih semua"');
    });

    it('offers no bulk button while nothing is picked', async () => {
        const page = await render([letter()]);

        expect(page.text).not.toContain('Kirim ulang yang dipilih');
    });
});
