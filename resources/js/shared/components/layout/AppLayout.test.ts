/** The menu offers what a person may open, and nothing else. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import AppLayout from './AppLayout.vue';

const inertia = vi.hoisted(() => ({
    can: {} as Record<string, boolean>,
    restricted: false,
    url: '/dashboard',
}));

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots, attrs }) =>
                () =>
                    h('a', { href: props.href, ...attrs }, slots.default?.()),
        }),
        router: { post: vi.fn() },
        usePage: () => ({
            url: inertia.url,
            flash: {},
            props: {
                appName: 'HRMS',
                auth: {
                    user: { name: 'Sari', email: 'sari@example.test' },
                    tenant: { name: 'Maju Jaya', slug: 'maju-jaya' },
                    tenants: [],
                    can: inertia.can,
                    restricted: inertia.restricted,
                    unread: 0,
                    time_zone: { name: 'Asia/Jakarta', label: 'WIB' },
                },
            },
        }),
    };
});

vi.mock('@/shared/components/layout/NavUser.vue', () => ({ default: { render: () => null } }));
vi.mock('@/shared/components/layout/TenantSwitcher.vue', () => ({ default: { render: () => null } }));
vi.mock('@/shared/components/layout/ThemeToggle.vue', () => ({ default: { render: () => null } }));
vi.mock('@/shared/components/layout/SidebarAutoClose.vue', () => ({ default: { render: () => null } }));

async function menu() {
    const html = await renderToString(createSSRApp({ render: () => h(AppLayout) }));

    return html.replace(/<!--.*?-->/g, '');
}

const links = (html: string) => [...html.matchAll(/<a[^>]*href="([^"#]+)"/g)].map(([, href]) => href);

beforeEach(() => {
    inertia.can = {};
    inertia.restricted = false;
    inertia.url = '/dashboard';
});

describe('the menu of analytics and audit', () => {
    it('offers nothing of it to someone who holds none of its permissions', async () => {
        const html = await menu();

        expect(links(html)).not.toContain('/analytics/reports');
        expect(links(html)).not.toContain('/audit/exports');
    });

    it('offers custom reports to whoever may look at analytics', async () => {
        inertia.can = { 'analytics.view': true };
        const html = await menu();

        expect(links(html)).toContain('/analytics/reports');
        expect(html).toContain('Laporan khusus');
        expect(links(html)).not.toContain('/audit/exports');
    });

    it('offers the approvals of exports to whoever may decide on them or keeps the trail, once', async () => {
        expect(links(await menu())).not.toContain('/analytics/approvals');

        for (const can of [{ 'employees.sensitive': true }, { 'audit.manage': true }] as Record<string, boolean>[]) {
            inertia.can = can;
            const html = await menu();

            expect(links(html).filter((href) => href === '/analytics/approvals')).toHaveLength(1);
            expect(html).toContain('Persetujuan ekspor');
        }
        // Someone who may only look at analytics is not led to a page that is not theirs.
        inertia.can = { 'analytics.view': true };
        expect(links(await menu())).not.toContain('/analytics/approvals');
    });

    it('offers the log of exports to whoever reads the trail', async () => {
        inertia.can = { 'audit.view': true };
        const html = await menu();

        expect(links(html)).toContain('/audit/exports');
        expect(html).toContain('Log ekspor');
        expect(links(html)).not.toContain('/analytics/reports');
    });

    it('keeps the log from someone limited to some branches, whose trail is not theirs', async () => {
        inertia.can = { 'analytics.view': true, 'audit.view': true };
        inertia.restricted = true;
        const html = await menu();

        expect(links(html)).toContain('/analytics/reports');
        expect(links(html)).not.toContain('/audit/exports');
    });

    it('marks the page of a run as inside reports', async () => {
        inertia.can = { 'analytics.view': true };
        inertia.url = '/analytics/runs/9b2c';
        const html = await menu();

        expect(html).toMatch(/href="\/analytics\/reports"[^>]*aria-current="page"/);
    });
});

describe('the menu of the dashboard and the catalog of metrics', () => {
    it('offers the catalog to whoever may look at analytics, once, and to no one else', async () => {
        expect(links(await menu())).not.toContain('/analytics/catalog');

        inertia.can = { 'analytics.view': true };
        const html = await menu();

        expect(links(html).filter((href) => href === '/analytics/catalog')).toHaveLength(1);
        expect(html).toContain('Katalog metrik');
        expect(html.match(/Katalog metrik/g)).toHaveLength(1);
    });

    it('marks the page of a metric as inside the dashboard, and the catalog as its own', async () => {
        inertia.can = { 'analytics.view': true };
        inertia.url = '/analytics/metrics/headcount';

        expect(await menu()).toMatch(/href="\/dashboard"[^>]*aria-current="page"/);

        inertia.url = '/analytics/catalog';
        const html = await menu();

        expect(html).toMatch(/href="\/analytics\/catalog"[^>]*aria-current="page"/);
        expect(html).not.toMatch(/href="\/dashboard"[^>]*aria-current="page"/);
    });
});

describe('the menu of compliance', () => {
    const audit = ['/audit/trail', '/audit/exports', '/audit/anomalies', '/audit/privileges', '/audit/retention'];

    it('offers none of it to someone who does not read the trail', async () => {
        inertia.can = { 'analytics.view': true, 'audit.manage': true };
        const html = await menu();

        for (const href of audit) {
            expect(links(html)).not.toContain(href);
        }
        expect(html).not.toContain('Kepatuhan');
    });

    it('offers the trail, the log of exports, the findings, who holds what, and retention to whoever reads the trail', async () => {
        inertia.can = { 'audit.view': true };
        const html = await menu();

        expect(html).toContain('Kepatuhan');
        for (const [href, label] of [
            ['/audit/trail', 'Jejak audit'],
            ['/audit/exports', 'Log ekspor'],
            ['/audit/anomalies', 'Anomali akses'],
            ['/audit/privileges', 'Hak akses'],
            ['/audit/retention', 'Retensi'],
        ] as const) {
            expect(links(html), href).toContain(href);
            expect(html).toContain(label);
        }
    });

    it('names the log of exports once, and not in two groups', async () => {
        inertia.can = { 'audit.view': true, 'analytics.view': true };
        const html = await menu();

        expect(links(html).filter((href) => href === '/audit/exports')).toHaveLength(1);
    });

    it('keeps all of it from someone limited to some branches, whose trail is not theirs', async () => {
        inertia.can = { 'audit.view': true };
        inertia.restricted = true;
        const html = await menu();

        for (const href of audit) {
            expect(links(html)).not.toContain(href);
        }
    });

    it('marks the page of a chain as inside the trail', async () => {
        inertia.can = { 'audit.view': true };
        inertia.url = '/audit/trail/chain/c-1';
        const html = await menu();

        expect(html).toMatch(/href="\/audit\/trail"[^>]*aria-current="page"/);
    });
});

describe('the menu of integrations', () => {
    const integrations = [
        ['/integrations/subscriptions', 'Langganan webhook'],
        ['/integrations/dead-letters', 'Antrean gagal'],
        ['/integrations/reconciliation', 'Rekonsiliasi event'],
        ['/integrations/health', 'Kesehatan integrasi'],
        ['/integrations/incidents', 'Insiden dukungan'],
    ] as const;

    it('offers none of it to someone who does not manage integrations', async () => {
        inertia.can = { 'audit.view': true, 'analytics.view': true };
        const html = await menu();

        for (const [href] of integrations) {
            expect(links(html)).not.toContain(href);
        }
    });

    it('offers all five pages to whoever manages them, once each', async () => {
        inertia.can = { 'integrations.manage': true };
        const html = await menu();

        for (const [href, label] of integrations) {
            expect(
                links(html).filter((found) => found === href),
                href,
            ).toHaveLength(1);
            expect(html).toContain(label);
        }
    });

    it('keeps them from someone limited to some branches', async () => {
        inertia.can = { 'integrations.manage': true };
        inertia.restricted = true;
        const html = await menu();

        for (const [href] of integrations) {
            expect(links(html)).not.toContain(href);
        }
    });

    it('marks the page of one reconciliation as inside reconciliation', async () => {
        inertia.can = { 'integrations.manage': true };
        inertia.url = '/integrations/reconciliation/9';
        const html = await menu();

        expect(html).toMatch(/href="\/integrations\/reconciliation"[^>]*aria-current="page"/);
    });
});
