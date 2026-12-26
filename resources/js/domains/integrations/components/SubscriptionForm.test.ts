/** Registering a receiver: what it asks, what it warns of, and what it leaves to another form. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { CatalogEvent, SecretRules, Subscription } from '../types';
import SubscriptionForm from './SubscriptionForm.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: {},
                processing: false,
                post: vi.fn(),
                put: vi.fn(),
                transform: vi.fn(),
                reset: vi.fn(),
            }),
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

const rules: SecretRules = {
    env_prefix: 'HRMS_INTEGRATION_',
    min_length: 24,
    max_length: 200,
    max_patterns: 20,
    max_subscriptions: 20,
};

const events: CatalogEvent[] = [
    { name: 'hrms.employee.created.v1', description: 'Karyawan dibuat', class: 'operational', deprecated: null },
    { name: 'hrms.payroll.locked.v1', description: 'Periode dikunci', class: 'financial', deprecated: null },
];

const saved = (patterns: string[]): Subscription => ({
    id: 4,
    name: 'Gudang data',
    url: 'https://penerima.example.test/hook',
    patterns,
    secret_kind: 'sealed',
    secret_reference: null,
    active: true,
    failures: 0,
    rotated_at: null,
    created_at: '2026-12-14T02:00:00Z',
    data_classes: [],
    free_text_events: [],
    secret_stale: false,
});

async function render(subscription: Subscription | null) {
    const html = await renderToString(
        createSSRApp({
            render: () =>
                h(SubscriptionForm, {
                    tenant: 't-1',
                    open: true,
                    events,
                    rules,
                    localAllowed: false,
                    subscription,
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

describe('a new subscription', () => {
    it('asks for a name, an address, the events, and the secret', async () => {
        const page = await render(null);

        for (const label of ['Nama', 'Alamat penerima', 'Event yang dikirim', 'Rahasia penandatangan']) {
            expect(page.text, label).toContain(label);
        }
        expect(page.text).toContain('Simpan langganan');
    });

    it('offers all events, each domain, and each event by name, so that it can be narrow', async () => {
        const page = await render(null);

        expect(page.text).toContain('Semua event');
        expect(page.text).toContain('hrms.employee.*');
        expect(page.text).toContain('hrms.payroll.*');
        expect(page.text).toContain('hrms.employee.created.v1');
        expect(page.text).toContain('Karyawan dibuat');
    });

    it('says that the address must be https and that the secret signs every delivery', async () => {
        const page = await render(null);

        expect(page.text).toContain('https');
        expect(page.text).toContain('menandatangani');
    });
});

describe('a subscription that is changed', () => {
    it('shows what it asks for now, and leaves the secret to its own form', async () => {
        const page = await render(saved(['hrms.employee.*']));

        expect(page.html).toContain('value="Gudang data"');
        expect(page.html).toContain('value="https://penerima.example.test/hook"');
        expect(page.text).toContain('Simpan perubahan');
        expect(page.text).toContain('Putar rahasia');
        expect(page.text).not.toContain('Rahasia penandatangan');
    });

    it('warns, for everything, that personal data, money, and free text leave with it, and asks to agree', async () => {
        const page = await render(saved(['*']));

        expect(page.text).toContain('data pribadi');
        expect(page.text).toContain('data keuangan');
        expect(page.text).toContain('Saya setuju semua event ini dikirim');
    });

    it('says which classes of data the patterns send away', async () => {
        const page = await render(saved(['hrms.payroll.*']));

        expect(page.text).toContain('Keuangan');
        expect(page.text).not.toContain('Saya setuju semua event ini dikirim');
    });
});
