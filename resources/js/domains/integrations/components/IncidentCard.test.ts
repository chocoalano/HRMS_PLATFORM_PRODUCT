/** An incident and its steps; the clock of the service level only where a target was agreed. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { Incident } from '../types';
import IncidentCard from './IncidentCard.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        useForm: (initial: Record<string, unknown>) =>
            reactive({ ...initial, errors: {}, processing: false, post: vi.fn(), transform: vi.fn() }),
    };
});

const incident = (parts: Partial<Incident> = {}): Incident => ({
    id: 7,
    kind: 'manual',
    severity: 'S2',
    title: 'Webhook gudang gagal',
    reference: { kind: 'subscription', id: '4' },
    status: 'open',
    automatic: false,
    opened_by: 'Sari Wijaya',
    opened_at: '2026-12-14T05:00:00Z',
    responded_by: null,
    responded_at: null,
    mitigated_at: null,
    mitigation: null,
    resolved_at: null,
    resolved_by: null,
    resolution: null,
    clock: { respond: null, restore: null },
    ...parts,
});

async function render(one: Incident, props: Record<string, unknown> = {}) {
    const html = await renderToString(
        createSSRApp({ render: () => h(IncidentCard, { tenant: 't-1', incident: one, ...props }) }),
    );

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('an incident', () => {
    it('says how bad it is, what it is about, and how far it has got', async () => {
        const page = await render(incident());

        expect(page.text).toContain('Webhook gudang gagal');
        expect(page.text).toContain('S2');
        expect(page.text).toContain('Terbuka');
        expect(page.text).toContain('Langganan 4');
    });

    it('says when the system opened it, and not a person', async () => {
        const page = await render(incident({ kind: 'dead_letters', automatic: true }));

        expect(page.text).toContain('Dibuka otomatis');
    });

    it('offers the steps that are still ahead of it', async () => {
        const open = await render(incident());
        const taken = await render(incident({ status: 'acknowledged' }));
        const held = await render(incident({ status: 'mitigated' }));
        const done = await render(incident({ status: 'resolved' }));

        expect(open.text).toContain('Akui');
        expect(open.text).toContain('Mitigasi');
        expect(open.text).toContain('Selesaikan');
        expect(taken.text).not.toContain('Akui');
        expect(taken.text).toContain('Mitigasi');
        expect(held.text).not.toContain('Mitigasi');
        expect(held.text).toContain('Selesaikan');
        expect(done.text).not.toContain('Akui');
        expect(done.text).not.toContain('Selesaikan');
    });

    it('shows the notes of what was done to hold it back and to end it', async () => {
        const page = await render(
            incident({
                status: 'resolved',
                mitigation: 'Dialihkan ke alamat cadangan',
                resolution: 'Penerima pulih',
                resolved_at: '2026-12-14T07:00:00Z',
            }),
        );

        expect(page.text).toContain('Dialihkan ke alamat cadangan');
        expect(page.text).toContain('Penerima pulih');
    });
});

describe('the clock of the service level', () => {
    it('is not there while no target was agreed', async () => {
        const page = await render(incident());

        expect(page.text).not.toContain('Jam SLA');
        expect(page.text).not.toContain('Respons dalam');
        expect(page.text).not.toContain('Pemulihan dalam');
    });

    it('shows the target and when it falls due, where one was agreed', async () => {
        const page = await render(
            incident({
                clock: {
                    respond: {
                        target_minutes: 30,
                        due_at: '2026-12-14T05:30:00Z',
                        done_at: null,
                        breached: false,
                        overrun: false,
                    },
                    restore: null,
                },
            }),
        );

        expect(page.text).toContain('Jam SLA');
        expect(page.text).toContain('Respons dalam 30 menit');
        expect(page.text).not.toContain('Pemulihan dalam');
    });

    it('says when a target was overrun, and when it was met late', async () => {
        const overrun = await render(
            incident({
                clock: {
                    respond: {
                        target_minutes: 30,
                        due_at: '2026-12-14T05:30:00Z',
                        done_at: null,
                        breached: true,
                        overrun: true,
                    },
                    restore: null,
                },
            }),
        );
        const late = await render(
            incident({
                status: 'resolved',
                clock: {
                    respond: null,
                    restore: {
                        target_minutes: 60,
                        due_at: '2026-12-14T06:00:00Z',
                        done_at: '2026-12-14T07:00:00Z',
                        breached: true,
                        overrun: false,
                    },
                },
            }),
        );

        expect(overrun.text).toContain('Melewati target');
        expect(late.text).toContain('Selesai terlambat');
    });
});
