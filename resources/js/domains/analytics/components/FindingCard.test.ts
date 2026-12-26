/** A finding of unusual access: what was found, and how it was dealt with. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { Finding } from '../types';
import FindingCard from './FindingCard.vue';

const answered = vi.hoisted(() => ({ errors: {} as Record<string, string> }));

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h, reactive } = await import('vue');

    return {
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    h('a', { href: props.href }, slots.default?.()),
        }),
        useForm: (initial: Record<string, unknown>) =>
            reactive({
                ...initial,
                errors: answered.errors,
                processing: false,
                clearErrors: vi.fn(),
                transform: vi.fn(),
                reset: vi.fn(),
                put: vi.fn(),
            }),
    };
});

const finding = (parts: Partial<Finding> = {}): Finding => ({
    id: 'fnd-1',
    rule: 'burst',
    rule_label: 'Lonjakan akses',
    actor: { sub: 'sub-eko', name: 'Eko Prasetyo' },
    window_start: '2026-12-14T03:00:00Z',
    window_end: '2026-12-14T03:10:00Z',
    count: 31,
    severity: 'high',
    evidence: 3,
    status: 'open',
    handled_by: null,
    handled_at: null,
    note: null,
    detected_at: '2026-12-14T03:15:00Z',
    ...parts,
});

async function render(one: Finding, manage = true) {
    const html = await renderToString(
        createSSRApp({ render: () => h(FindingCard, { finding: one, tenant: 't-1', can: { manage } }) }),
    );

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('a finding', () => {
    it('says what was found, of whom, when, and how much', async () => {
        const page = await render(finding());

        for (const word of ['Lonjakan akses', 'Eko Prasetyo', 'Tinggi', '31', '3 baris bukti']) {
            expect(page.text, word).toContain(word);
        }
        expect(page.text).toContain('Terbuka');
    });

    it('leads to the trail of that person in that window', async () => {
        const page = await render(finding());

        expect(page.html).toContain('href="/audit/trail?actor=sub-eko&amp;from=2026-12-14&amp;until=2026-12-14"');
    });

    it('can be acknowledged or dismissed, with a note that is asked for', async () => {
        const page = await render(finding());

        expect(page.text).toContain('Catatan penanganan');
        expect(page.text).toContain('(wajib)');
        expect(page.text).toContain('Akui');
        expect(page.text).toContain('Abaikan');
    });

    it('is only read by someone who may not keep the trail', async () => {
        const page = await render(finding(), false);

        expect(page.text).toContain('Eko Prasetyo');
        expect(page.text).not.toContain('Akui');
        expect(page.text).not.toContain('Abaikan');
        expect(page.text).not.toContain('Catatan penanganan');
    });

    it('shows how a decided one was dealt with, and offers nothing more', async () => {
        const page = await render(
            finding({
                status: 'acknowledged',
                handled_by: 'Penjaga Jejak',
                handled_at: '2026-12-14T04:00:00Z',
                note: 'Sudah dicek dengan atasan',
            }),
        );

        expect(page.text).toContain('Diakui');
        expect(page.text).toContain('Penjaga Jejak');
        expect(page.text).toContain('Sudah dicek dengan atasan');
        expect(page.text).not.toContain('Abaikan');
    });

    it('says what the server answered beside the note', async () => {
        answered.errors = { note: 'Isi catatan penanganan.' };
        const page = await render(finding());
        answered.errors = {};

        expect(page.text).toContain('Isi catatan penanganan.');
    });
});
