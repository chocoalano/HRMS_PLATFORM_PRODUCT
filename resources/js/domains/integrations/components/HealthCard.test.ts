/** One connection and how it is doing: a thing nobody set up is not a healthy one. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { HealthConnection } from '../types';
import HealthCard from './HealthCard.vue';

vi.mock('@inertiajs/vue3', () => ({ usePage: () => ({ props: { appName: 'Acme' } }) }));

const connection = (parts: Partial<HealthConnection> = {}): HealthConnection => ({
    key: 'subscription:4',
    kind: 'subscription',
    name: 'Gudang data',
    status: 'healthy',
    oldest_waiting_seconds: null,
    tried: 40,
    errors: 2,
    error_percent: 5,
    latency: { p50_ms: 120, p95_ms: 480 },
    last_success_at: '2026-12-14T05:00:00Z',
    freshness_seconds: null,
    known: [],
    ...parts,
});

async function render(one: HealthConnection) {
    const html = await renderToString(createSSRApp({ render: () => h(HealthCard, { connection: one }) }));

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('a connection that works', () => {
    it('is called healthy, with how it did in the last day', async () => {
        const page = await render(connection());

        expect(page.text).toContain('Gudang data');
        expect(page.text).toContain('Sehat');
        expect(page.text).toContain('2 dari 40 percobaan gagal (5%)');
        expect(page.text).toContain('p50 120 ms');
        expect(page.text).toContain('p95 480 ms');
        expect(page.text).toContain('Terakhir berhasil');
    });

    it('says how long the oldest thing has waited', async () => {
        const page = await render(connection({ oldest_waiting_seconds: 1200 }));

        expect(page.text).toContain('Menunggu paling lama 20 menit');
    });

    it('says when nothing waits', async () => {
        const page = await render(connection({ oldest_waiting_seconds: null }));

        expect(page.text).toContain('Tidak ada yang menunggu');
    });
});

describe('a connection that does not', () => {
    it('is called degraded or failed in its own words', async () => {
        expect((await render(connection({ status: 'degraded' }))).text).toContain('Menurun');
        expect((await render(connection({ status: 'failed' }))).text).toContain('Gagal');
    });
});

describe('a connection nobody set up', () => {
    const empty = () =>
        connection({
            key: 'subscriptions',
            name: 'Langganan webhook',
            status: 'not_configured',
            tried: 0,
            errors: 0,
            error_percent: null,
            latency: null,
            last_success_at: null,
        });

    it('is called not configured, and never healthy', async () => {
        const page = await render(empty());

        expect(page.text).toContain('Belum dikonfigurasi');
        expect(page.text).not.toContain('Sehat');
        expect(page.text).toContain('Belum ada yang diatur');
    });

    it('shows no figures it has not got', async () => {
        const page = await render(empty());

        expect(page.text).not.toContain('percobaan');
        expect(page.text).not.toContain('p50');
        expect(page.text).not.toContain('Terakhir berhasil');
    });
});

describe('the platform’s sign-in', () => {
    const sso = () =>
        connection({
            key: 'sso',
            kind: 'sso',
            name: 'SSO-AUTH',
            status: 'managed',
            tried: 0,
            errors: 0,
            error_percent: null,
            latency: null,
            last_success_at: null,
            known: [
                { label: 'suspended', count: 3 },
                { label: 'deleted', count: 1 },
            ],
        });

    it('is said to be run by the platform, and not judged', async () => {
        const page = await render(sso());

        expect(page.text).toContain('Dikelola platform');
        expect(page.text).not.toContain('Sehat');
        expect(page.text).toContain('Acme tidak menilai kesehatannya');
        expect(page.text).not.toContain('HRMS');
    });

    it('shows only what the application knows: how many accounts were put aside', async () => {
        const page = await render(sso());

        expect(page.text).toContain('Akun ditangguhkan');
        expect(page.text).toContain('3');
        expect(page.text).toContain('Akun dihapus');
    });
});

describe('a machine that has been silent', () => {
    it('says for how long', async () => {
        const page = await render(
            connection({ kind: 'machines', key: 'machines', name: 'Mesin absensi', freshness_seconds: 7200 }),
        );

        expect(page.text).toContain('Mesin yang terdiam paling lama: 2 jam');
    });
});
