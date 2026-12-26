/** Opening an incident by hand. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import IncidentForm from './IncidentForm.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        useForm: (initial: Record<string, unknown>) =>
            reactive({ ...initial, errors: {}, processing: false, post: vi.fn(), transform: vi.fn(), reset: vi.fn() }),
    };
});

vi.mock('@/shared/components/ui/sheet', async () => {
    const { defineComponent, h } = await import('vue');
    const part = (tag: string) =>
        defineComponent({
            setup:
                (_, { slots }) =>
                () =>
                    h(tag, slots.default?.()),
        });

    return {
        Sheet: part('div'),
        SheetContent: part('div'),
        SheetDescription: part('p'),
        SheetFooter: part('div'),
        SheetHeader: part('div'),
        SheetTitle: part('h2'),
        SheetTrigger: part('div'),
    };
});

async function render() {
    const html = await renderToString(createSSRApp({ render: () => h(IncidentForm, { tenant: 't-1', open: true }) }));

    return html
        .replace(/<!--.*?-->/g, '')
        .replace(/<[^>]+>/g, ' ')
        .replace(/\s+/g, ' ');
}

describe('opening an incident', () => {
    it('asks how bad it is, what it is, and what it is about', async () => {
        const text = await render();

        for (const label of ['Tingkat', 'Judul', 'Jenis rujukan', 'Nomor rujukan']) {
            expect(text, label).toContain(label);
        }
        expect(text).toContain('Buka insiden');
    });

    it('says what each severity stands for, so that nobody has to guess', async () => {
        const text = await render();

        for (const meaning of [
            'S1: Layanan mati total',
            'S2: Fungsi utama terganggu',
            'S3: Sebagian fungsi terganggu',
            'S4: Gangguan kecil',
        ]) {
            expect(text, meaning).toContain(meaning);
        }
        expect(text).not.toContain('disepakati dengan klien');
        expect(text).not.toMatch(/\d+\s*(menit|jam)/i);
    });
});
