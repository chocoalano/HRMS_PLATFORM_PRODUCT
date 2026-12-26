/** A correction is a note beside a row, and the reason is the point of it. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { TrailEntry } from '../types';
import CorrectionDialog from './CorrectionDialog.vue';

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

// A dialog draws into the body when it is open; here its content is drawn where it stands.
vi.mock('@/shared/components/ui/dialog', async () => {
    const { defineComponent, h } = await import('vue');
    const part = (tag: string) =>
        defineComponent({
            setup:
                (_, { slots }) =>
                () =>
                    h(tag, slots.default?.()),
        });

    return {
        Dialog: part('div'),
        DialogContent: part('div'),
        DialogDescription: part('p'),
        DialogFooter: part('div'),
        DialogHeader: part('div'),
        DialogTitle: part('h2'),
        DialogTrigger: part('div'),
    };
});

const entry: TrailEntry = {
    id: 7,
    at: '2026-12-14T05:00:00Z',
    actor: { sub: 'sub-1', name: 'Auditor Intan' },
    action: 'employee.updated',
    label: 'Data karyawan diubah',
    category: 'change',
    sensitive: false,
    subject: null,
    correlation_id: null,
    purpose: null,
    meta: {},
    before: null,
    after: null,
    corrections: [],
};

async function render(props: Record<string, unknown> = {}) {
    const html = await renderToString(
        createSSRApp({ render: () => h(CorrectionDialog, { open: true, tenant: 't-1', entry, ...props }) }),
    );

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('writing a correction', () => {
    it('says the row stays as it was and that the note is written beside it', async () => {
        const page = await render();

        expect(page.text).toContain('Baris asli tidak diubah');
        expect(page.text).toContain('catatan di sampingnya');
        expect(page.text).toContain('Data karyawan diubah');
    });

    it('wants a reason', async () => {
        const page = await render();

        expect(page.text).toContain('Alasan');
        expect(page.text).toContain('(wajib)');
    });

    it('asks whether it only adds to the row or says another is right', async () => {
        const page = await render();

        expect(page.text).toContain('Jenis catatan');
        expect(page.text).toContain('Catatan');
    });

    it('says what the server answered beside the reason', async () => {
        const page = await render({ errors: { reason: 'Isi alasannya.' } });

        expect(page.text).toContain('Isi alasannya.');
    });

    it('draws nothing of a form for a row that is not there', async () => {
        const page = await render({ entry: null });

        expect(page.text).not.toContain('(wajib)');
    });
});
