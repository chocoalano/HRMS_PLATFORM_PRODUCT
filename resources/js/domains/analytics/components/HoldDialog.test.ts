/** A hold keeps rows from being counted as disposable; it deletes nothing, and says so. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { LegalHold } from '../types';
import HoldDialog from './HoldDialog.vue';
import ReleaseDialog from './ReleaseDialog.vue';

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

async function render(component: Component, props: Record<string, unknown> = {}) {
    const html = await renderToString(
        createSSRApp({ render: () => h(component, { open: true, tenant: 't-1', ...props }) }),
    );

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

const hold: LegalHold = {
    id: 5,
    scope: { kind: 'object', object: 'employee:7' },
    reason: 'Sengketa PHK',
    placed_by: 'Penjaga Jejak',
    placed_at: '2026-12-14T05:00:00Z',
    released: null,
};

describe('placing a hold', () => {
    it('says it deletes nothing and only keeps rows out of the count of what could be let go', async () => {
        const page = await render(HoldDialog);

        expect(page.text).toContain('tidak menghapus apa pun');
        expect(page.text).toContain('layak dilepas');
    });

    it('wants a reason, and a scope that says what it keeps', async () => {
        const page = await render(HoldDialog);

        expect(page.text).toContain('Alasan');
        expect(page.text).toContain('(wajib)');
        expect(page.text).toContain('Yang ditahan');
    });

    it('begins with what a row it was opened from names', async () => {
        const page = await render(HoldDialog, { initial: { scope: 'object', object: 'employee:7' } });

        expect(page.html).toContain('value="employee:7"');
    });

    it('asks for the person of an actor hold, and for the days of a period one', async () => {
        const actor = await render(HoldDialog, { initial: { scope: 'actor', actor: 'sub-9' } });
        const period = await render(HoldDialog, { initial: { scope: 'period' } });

        expect(actor.text).toContain('ID akun pelaku');
        expect(actor.html).toContain('value="sub-9"');
        expect(period.text).toContain('Dari tanggal');
        expect(period.text).toContain('Sampai tanggal');
    });

    it('says what the server answered', async () => {
        const page = await render(HoldDialog, { errors: { scope: 'Lingkup penahanan tidak sah.' } });

        expect(page.text).toContain('Lingkup penahanan tidak sah.');
    });
});

describe('releasing a hold', () => {
    it('names the hold and wants a reason', async () => {
        const page = await render(ReleaseDialog, { hold });

        expect(page.text).toContain('Objek employee:7');
        expect(page.text).toContain('Sengketa PHK');
        expect(page.text).toContain('(wajib)');
    });

    it('says the rows come back into the count and nothing is deleted', async () => {
        const page = await render(ReleaseDialog, { hold });

        expect(page.text).toContain('tidak menghapus apa pun');
    });

    it('draws no form for a hold that is not there', async () => {
        const page = await render(ReleaseDialog, { hold: null });

        expect(page.text).not.toContain('(wajib)');
    });
});
