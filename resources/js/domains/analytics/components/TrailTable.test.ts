/** What a row of the trail shows, and what it never offers. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { TrailEntry } from '../types';
import TrailTable from './TrailTable.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h } = await import('vue');

    return {
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    h('a', { href: props.href }, slots.default?.()),
        }),
    };
});

const entry = (parts: Partial<TrailEntry> = {}): TrailEntry => ({
    id: 7,
    at: '2026-12-14T05:00:00Z',
    actor: { sub: 'sub-1', name: 'Auditor Intan' },
    action: 'employee.updated',
    label: 'Data karyawan diubah',
    category: 'change',
    sensitive: false,
    subject: { text: 'E-1', kind: 'employee', id: 1, name: 'Dewi Lestari' },
    correlation_id: 'c-1',
    purpose: null,
    meta: { changed: ['phone', 'address'], count: 2 },
    before: null,
    after: null,
    corrections: [],
    ...parts,
});

async function render(entries: TrailEntry[], manage = false) {
    const html = await renderToString(createSSRApp({ render: () => h(TrailTable, { entries, can: { manage } }) }));

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('a row of the trail', () => {
    it('says when, who, what, and about whom, in words', async () => {
        const page = await render([entry()]);

        for (const word of ['Data karyawan diubah', 'Perubahan', 'Auditor Intan', 'E-1', 'Dewi Lestari']) {
            expect(page.text).toContain(word);
        }
        expect(page.text).toMatch(/Des 2026/);
        expect(page.text).toContain('WIB');
    });

    it('shows the meta the server let through, and only that', async () => {
        const page = await render([entry()]);

        expect(page.text).toContain('phone');
        expect(page.text).toContain('address');
        expect(page.text).not.toContain('gaji');
    });

    it('says the rest is hidden when the server let nothing through', async () => {
        const page = await render([entry({ meta: null, action: 'zzz.unknown', label: null, category: null })]);

        expect(page.text).toContain('Isi rinci disembunyikan');
        expect(page.text).toContain('zzz.unknown');
    });

    it('does not say hidden of a row that simply has nothing more', async () => {
        const page = await render([entry({ meta: {} })]);

        expect(page.text).not.toContain('Isi rinci disembunyikan');
    });

    it('leads to the chain of its correlation id, when it has one', async () => {
        const some = await render([entry()]);
        const none = await render([entry({ correlation_id: null })]);

        expect(some.html).toContain('href="/audit/trail/chain/c-1"');
        expect(none.html).not.toContain('/audit/trail/chain/');
    });

    it('says why, when the row asked for a purpose', async () => {
        const page = await render([entry({ purpose: 'Rapat direksi' })]);

        expect(page.text).toContain('Rapat direksi');
    });

    it('names the fingerprints as cut short, and no value', async () => {
        const page = await render([entry({ before: 'a1b2c3d4', after: 'e5f6a7b8' })]);

        expect(page.text).toContain('a1b2c3d4');
        expect(page.text).toContain('e5f6a7b8');
        expect(page.text).toContain('Sidik');
    });

    it('shows the notes beside it, with who wrote them, and keeps the row as it was', async () => {
        const page = await render([
            entry({
                corrections: [
                    {
                        id: 1,
                        audit_event_id: 7,
                        kind: 'supersedes',
                        reason: 'Yang benar nomor lain',
                        by: 'Penjaga Jejak',
                        at: '2026-12-15T03:00:00Z',
                    },
                ],
            }),
        ]);

        expect(page.text).toContain('Catatan koreksi');
        expect(page.text).toContain('Yang benar nomor lain');
        expect(page.text).toContain('Penjaga Jejak');
        expect(page.text).toContain('Menggantikan');
        expect(page.text).toContain('Data karyawan diubah');
    });

    it('marks an action that is sensitive', async () => {
        const page = await render([entry({ sensitive: true })]);

        expect(page.text).toContain('Sensitif');
    });
});

describe('what may be done with a row', () => {
    const buttons = (html: string) =>
        [...html.matchAll(/<button[^>]*>([\s\S]*?)<\/button>/g)].map(([, text]) =>
            text!.replace(/<[^>]+>/g, '').trim(),
        );

    it('has no button that changes or removes it, for anyone', async () => {
        for (const manage of [false, true]) {
            const { html, text } = await render([entry()], manage);

            for (const word of ['Ubah', 'Edit', 'Hapus', 'Delete', 'Simpan perubahan']) {
                expect(text, word).not.toContain(word);
            }
            expect(html).not.toMatch(/method="(put|delete)"/i);
        }
    });

    it('offers a correction, as a note beside the row, to whoever keeps the trail', async () => {
        const { html } = await render([entry()], true);

        expect(buttons(html)).toContain('Koreksi');
    });

    it('offers no button at all to whoever only reads', async () => {
        const { html, text } = await render([entry()], false);

        expect(buttons(html)).toEqual([]);
        expect(text).not.toContain('Koreksi');
    });
});
