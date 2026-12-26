/** What a person is told when asking for the file of a run, and what they may take. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { Can, Export } from '../types';
import ExportDialog from './ExportDialog.vue';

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
                put: vi.fn(),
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

const now = Date.parse('2026-12-14T10:00:00Z');
const everything: Can = { manage: true, export: true, approve: false };

const ready = (parts: Partial<Export> = {}): Export => ({
    id: 7,
    report_id: 'rep-1',
    run_id: 'run-1',
    status: 'approved',
    class: 'sensitive',
    format: 'csv',
    purpose: 'Rapat direksi',
    expires_at: '2026-12-15T09:00:00Z',
    downloads_left: 1,
    created_at: '2026-12-14T09:00:00Z',
    ...parts,
});

async function render(props: Record<string, unknown>, component: Component = ExportDialog) {
    const html = await renderToString(
        createSSRApp({
            render: () =>
                h(component, {
                    open: true,
                    tenant: 't-1',
                    runId: 'run-1',
                    reportClass: 'sensitive',
                    needsApprovalWhenConfidential: false,
                    can: everything,
                    exports: [],
                    now,
                    ...props,
                }),
        }),
    );

    return html.replace(/<!--.*?-->/g, '');
}

describe('asking for a file', () => {
    it('wants a purpose for rows about people and for money, and not for a count', async () => {
        const confidential = await render({ reportClass: 'confidential' });
        const sensitive = await render({ reportClass: 'sensitive' });
        const internal = await render({ reportClass: 'internal' });

        expect(confidential).toContain('(wajib)');
        expect(sensitive).toContain('(wajib)');
        expect(internal).not.toContain('(wajib)');
        expect(internal).toContain('Tujuan');
    });

    it('says who must agree to it', async () => {
        expect(await render({ reportClass: 'sensitive' })).toContain('disetujui orang lain');
        expect(await render({ reportClass: 'confidential' })).not.toContain('disetujui orang lain');
        expect(await render({ reportClass: 'confidential', needsApprovalWhenConfidential: true })).toContain(
            'disetujui orang lain',
        );
    });

    it('says that the mark on the file does not stop copying', async () => {
        const html = await render({ reportClass: 'confidential' });

        expect(html).toContain('Watermark tidak mencegah penyalinan');
        expect(html).toContain('ditelusuri');
    });

    it('tells someone who may not export that rows about people are not theirs to ask for', async () => {
        const html = await render({ reportClass: 'sensitive', can: { ...everything, export: false } });

        expect(html).toContain('Anda tidak punya izin mengekspor');
        expect(html).not.toContain('Ajukan ekspor');
    });

    it('lets someone who may only look ask for a count', async () => {
        const html = await render({ reportClass: 'internal', can: { ...everything, export: false } });

        expect(html).toContain('Ajukan ekspor');
        expect(html).not.toContain('Anda tidak punya izin mengekspor');
    });

    it('shows the errors the server gave, beside the purpose', async () => {
        const html = await render({ reportClass: 'sensitive', errors: { purpose: 'Isi keperluan ekspor.' } });

        expect(html).toContain('Isi keperluan ekspor.');
    });
});

describe('taking a file', () => {
    it('offers it while the grant is good', async () => {
        const html = await render({ exports: [ready()] });

        expect(html).toContain('Siap diunduh');
        expect(html).toContain('href="/analytics/runs/run-1/file?export=7"');
        expect(html).toContain('Unduh');
    });

    it('takes the button away once the time is up, even if the page was drawn before', async () => {
        const html = await render({ exports: [ready({ expires_at: '2026-12-14T09:59:00Z' })] });

        expect(html).not.toContain('/file?export=7');
        expect(html).not.toContain('>Unduh<');
        expect(html).toContain('Kedaluwarsa');
    });

    it('has no button for a request that waits, was refused, was taken back or was used', async () => {
        for (const status of ['pending', 'rejected', 'revoked', 'spent'] as const) {
            const html = await render({ exports: [ready({ status })] });

            expect(html, status).not.toContain('/file?export=7');
        }
    });

    it('says a grant waits for someone else', async () => {
        const html = await render({ exports: [ready({ status: 'pending', expires_at: null })] });

        expect(html).toContain('Menunggu persetujuan');
    });
});
