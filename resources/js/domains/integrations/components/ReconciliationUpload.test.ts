/** Checking what a receiver got against a list of event ids it gives. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import ReconciliationUpload from './ReconciliationUpload.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: {},
                processing: false,
                clearErrors: vi.fn(),
                transform: vi.fn(),
                reset: vi.fn(),
                post: vi.fn(),
            }),
    };
});

const limits = { max_ids: 50000, max_bytes: 5 * 1024 * 1024, reported_rows: 100 };

async function render(props: Record<string, unknown> = {}) {
    const html = await renderToString(
        createSSRApp({
            render: () =>
                h(ReconciliationUpload, {
                    tenant: 't-1',
                    today: '2026-12-14',
                    limits,
                    subscriptions: [{ id: 4, name: 'Gudang data', active: true }],
                    ...props,
                }),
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

describe('the form of a reconciliation', () => {
    it('asks for the days and for the list, which is chosen with the file picker', async () => {
        const page = await render();

        for (const label of ['Dari tanggal', 'Sampai tanggal', 'Langganan penerima', 'Daftar ID event']) {
            expect(page.text, label).toContain(label);
        }
        expect(page.text).toContain('Pilih file');
        expect(page.text).toContain('Belum ada file dipilih');
        expect(page.html).toContain('type="file"');
        expect(page.html).toContain('data-tour="unggah"');
    });

    it('says what a list is, and how big it may be', async () => {
        const page = await render();

        expect(page.text).toContain('satu kolom');
        expect(page.text).toContain('UUID');
        expect(page.text).toContain('50.000');
        expect(page.text).toContain('5 MB');
        expect(page.text).toContain('tidak disimpan');
    });

    it('offers the run that needs no list, which makes what was never made', async () => {
        const page = await render();

        expect(page.text).toContain('Periksa internal');
        expect(page.text).toContain('Periksa dengan daftar');
    });

    it('says when there is no subscription to check a list against', async () => {
        const page = await render({ subscriptions: [{ id: 4, name: 'Gudang data', active: false }] });

        expect(page.text).toContain('Belum ada langganan yang aktif');
    });
});
