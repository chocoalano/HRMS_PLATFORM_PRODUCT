/** The four states of every page of the operator of integrations, and its guide and tour. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, type Component, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type {
    DeadLetter as DeadLetterRow,
    DeadLetterItem,
    Health,
    Incident,
    ReconciliationDetail,
    ReconciliationRun,
    SecretRules,
    SlaTarget,
    Subscription,
} from '../../types';
import DeadLetter from './DeadLetter.vue';
import DeadLetters from './DeadLetters.vue';
import HealthPage from './Health.vue';
import Incidents from './Incidents.vue';
import Reconciliation from './Reconciliation.vue';
import Subscriptions from './Subscriptions.vue';

const inertia = vi.hoisted(() => ({
    can: {} as Record<string, boolean>,
    errors: {} as Record<string, string>,
}));

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h, reactive } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    h('a', { href: props.href }, slots.default?.()),
        }),
        router: { reload: vi.fn(), get: vi.fn(), post: vi.fn() },
        usePage: () => ({
            props: { appName: 'Acme', errors: inertia.errors, auth: { can: inertia.can } },
            flash: {},
        }),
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
                delete: vi.fn(),
            }),
    };
});

const rules: SecretRules = {
    env_prefix: 'HRMS_INTEGRATION_6F1C2A528D0E4C1B9A573E0D1B7A4C11_',
    min_length: 24,
    max_length: 200,
    max_patterns: 20,
    max_subscriptions: 20,
};

async function render(page: Component, props: Record<string, unknown>) {
    const html = await renderToString(createSSRApp({ render: () => h(page, { tenant: 't-1', ...props }) }));

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

beforeEach(() => {
    inertia.can = { 'integrations.manage': true };
    inertia.errors = {};
});

describe('the subscriptions', () => {
    const subscription = (parts: Partial<Subscription> = {}): Subscription => ({
        id: 4,
        name: 'Gudang data',
        url: 'https://penerima.example.test/hook',
        patterns: ['hrms.employee.*'],
        secret_kind: 'env',
        secret_reference: 'env:HRMS_INTEGRATION_6F1C2A528D0E4C1B9A573E0D1B7A4C11_ERP',
        active: true,
        failures: 0,
        rotated_at: null,
        created_at: '2026-12-14T02:00:00Z',
        data_classes: ['operational'],
        free_text_events: [],
        secret_stale: false,
        ...parts,
    });
    const props = { events: [], rules, local_allowed: false };

    it('is loading until the list comes', async () => {
        const page = await render(Subscriptions, { ...props, subscriptions: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.html).toContain('data-slot="skeleton"');
        expect(page.text).not.toContain('Belum ada langganan');
    });

    it('says there is none, and how to make one', async () => {
        const page = await render(Subscriptions, { ...props, subscriptions: [] });

        expect(page.text).toContain('Belum ada langganan');
        expect(page.text).toContain('Buat langganan');
    });

    it('lists each receiver with its patterns, its state, and how its secret is kept', async () => {
        const page = await render(Subscriptions, {
            ...props,
            subscriptions: [
                subscription(),
                subscription({
                    id: 5,
                    name: 'Arsip',
                    secret_kind: 'sealed',
                    secret_reference: null,
                    active: false,
                }),
            ],
        });

        expect(page.text).toContain('Gudang data');
        expect(page.text).toContain('hrms.employee.*');
        expect(page.text).toContain('env:HRMS_INTEGRATION_6F1C2A528D0E4C1B9A573E0D1B7A4C11_ERP');
        expect(page.text).toContain('Rahasia tersimpan terenkripsi');
        expect(page.text).toContain('Nonaktif');
        expect(page.text).toContain('Putar rahasia');
    });

    it('says the rule for the name of a variable, and that a saved secret is not shown again', async () => {
        const page = await render(Subscriptions, { ...props, subscriptions: [subscription()] });

        expect(page.text).toContain('berawalan HRMS_INTEGRATION_6F1C2A528D0E4C1B9A573E0D1B7A4C11_');
        expect(page.text).toContain('variabel organisasi lain');
        expect(page.text).toContain('tidak ditampilkan lagi');
    });

    it('marks a reference from before the prefix of the organisation as one to replace', async () => {
        const page = await render(Subscriptions, {
            ...props,
            subscriptions: [
                subscription({ secret_reference: 'env:HRMS_INTEGRATION_ERP', secret_stale: true }),
                subscription({ id: 5, name: 'Arsip' }),
            ],
        });

        expect(page.text).toContain('Perlu diganti');
        expect(page.text.match(/Variabel rahasia ini tidak berawalan/g)).toHaveLength(1);
        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('pengiriman gagal sampai rahasianya diputar');
    });

    it('says what went wrong', async () => {
        inertia.errors = { subscription: 'Paling banyak 20 langganan.' };
        const page = await render(Subscriptions, { ...props, subscriptions: [] });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Paling banyak 20 langganan.');
    });

    it('tells someone who does not manage integrations, and shows nothing', async () => {
        inertia.can = {};
        const page = await render(Subscriptions, { ...props, subscriptions: [subscription()] });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Gudang data');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(Subscriptions, { ...props, subscriptions: [] });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="langganan"');
        expect(page.html).toContain('data-tour="buat"');
    });
});

describe('the queue of what failed', () => {
    const letter = (parts: Partial<DeadLetterRow> = {}): DeadLetterRow => ({
        source: 'webhook',
        id: 12,
        event: 'hrms.employee.created.v1',
        reference: 'e-1',
        target: 'Gudang data',
        attempts: 6,
        error: 'Penerima menjawab HTTP 500',
        failed_at: '2026-12-14T05:00:00Z',
        ...parts,
    });
    const props = { source: '', bulk_max: 100, reason_max: 500 };

    it('is loading until the queue comes', async () => {
        const page = await render(DeadLetters, { ...props, letters: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).not.toContain('Antrean gagal kosong');
    });

    it('says there is nothing waiting', async () => {
        const page = await render(DeadLetters, { ...props, letters: [] });

        expect(page.text).toContain('Antrean gagal kosong');
    });

    it('says what a source with nothing in it means when it is the one chosen', async () => {
        const page = await render(DeadLetters, { ...props, source: 'inbox', letters: [] });

        expect(page.text).toContain('Tidak ada butir gagal dari Webhook masuk');
    });

    it('shows what failed, from where, and why', async () => {
        const page = await render(DeadLetters, { ...props, letters: [letter()] });

        expect(page.text).toContain('Webhook keluar');
        expect(page.text).toContain('hrms.employee.created.v1');
        expect(page.text).toContain('Penerima menjawab HTTP 500');
        expect(page.html).toContain('data-tour="antrean"');
    });

    it('leads from each item to its masked content', async () => {
        const page = await render(DeadLetters, { ...props, letters: [letter()] });

        expect(page.html).toContain('href="/integrations/dead-letters/webhook/12"');
        expect(page.text).toContain('Lihat isi');
    });

    it('leads to the accounting queue, which is not copied here', async () => {
        const page = await render(DeadLetters, { ...props, letters: [] });

        expect(page.html).toContain('href="/integrations/deliveries"');
    });

    it('says what went wrong', async () => {
        inertia.errors = { letter: 'Butir itu tidak ada di antrean gagal.' };
        const page = await render(DeadLetters, { ...props, letters: [letter()] });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Butir itu tidak ada di antrean gagal.');
    });

    it('tells someone who does not manage integrations', async () => {
        inertia.can = {};
        const page = await render(DeadLetters, { ...props, letters: [letter()] });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Penerima menjawab HTTP 500');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(DeadLetters, { ...props, letters: [] });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="sumber"');
    });
});

describe('the reconciliation', () => {
    const run = (parts: Partial<ReconciliationRun> = {}): ReconciliationRun => ({
        id: 9,
        kind: 'list',
        subscription: 'Gudang data',
        window_from: '2026-12-01T00:00:00Z',
        window_to: '2026-12-15T00:00:00Z',
        published: 10,
        received: 11,
        matched: 8,
        missing: 2,
        unknown: 1,
        duplicates: 3,
        orphans: 0,
        recreated: 0,
        redelivered: 0,
        redelivered_at: null,
        created_at: '2026-12-14T05:00:00Z',
        can_redeliver: true,
        ...parts,
    });
    const detail = (): ReconciliationDetail => ({
        ...run(),
        missing_ids: ['6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11'],
        missing_total: 2,
        unknown_ids: [],
        unknown_total: 1,
    });
    const props = {
        today: '2026-12-14',
        subscriptions: [{ id: 4, name: 'Gudang data', active: true }],
        limits: { max_ids: 50000, max_bytes: 5 * 1024 * 1024, reported_rows: 100 },
        payroll_path: '/payroll/reconciliation',
        selected: null,
    };

    it('is loading until the runs come', async () => {
        const page = await render(Reconciliation, { ...props, runs: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).not.toContain('Belum ada rekonsiliasi');
    });

    it('says there has been none', async () => {
        const page = await render(Reconciliation, { ...props, runs: [] });

        expect(page.text).toContain('Belum ada rekonsiliasi');
    });

    it('lists the runs with what each found', async () => {
        const page = await render(Reconciliation, { ...props, runs: [run(), run({ id: 8, kind: 'internal' })] });

        expect(page.text).toContain('Gudang data');
        expect(page.text).toContain('Internal');
        expect(page.text).toContain('Dengan daftar');
        expect(page.html).toContain('href="/integrations/reconciliation/9"');
    });

    it('shows the result of a run in three groups', async () => {
        const page = await render(Reconciliation, { ...props, runs: [run()], selected: detail() });

        expect(page.text).toContain('Kurang di penerima');
        expect(page.text).toContain('Tak dikenal di Acme');
        expect(page.text).toContain('Cocok di kedua pihak');
    });

    it('links the payroll reconciliation instead of copying it', async () => {
        const page = await render(Reconciliation, { ...props, runs: [] });

        expect(page.html).toContain('href="/payroll/reconciliation"');
        expect(page.text).toContain('Rekonsiliasi akuntansi payroll');
    });

    it('says what went wrong with the list', async () => {
        inertia.errors = { file: 'Baris 3: bukan UUID.' };
        const page = await render(Reconciliation, { ...props, runs: [] });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Baris 3: bukan UUID.');
    });

    it('tells someone who does not manage integrations', async () => {
        inertia.can = {};
        const page = await render(Reconciliation, { ...props, runs: [run()] });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Gudang data');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(Reconciliation, { ...props, runs: [] });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="unggah"');
        expect(page.html).toContain('data-tour="riwayat"');
    });
});

describe('the health of the connections', () => {
    const health = (parts: Partial<Health> = {}): Health => ({
        at: '2026-12-14T05:00:00Z',
        worst: 'healthy',
        connections: [
            {
                key: 'outbox',
                kind: 'outbox',
                name: 'Webhook platform',
                status: 'healthy',
                oldest_waiting_seconds: null,
                tried: 12,
                errors: 0,
                error_percent: 0,
                latency: null,
                last_success_at: '2026-12-14T04:59:00Z',
                freshness_seconds: null,
                known: [],
            },
            {
                key: 'subscriptions',
                kind: 'subscription',
                name: 'Langganan webhook',
                status: 'not_configured',
                oldest_waiting_seconds: null,
                tried: 0,
                errors: 0,
                error_percent: null,
                latency: null,
                last_success_at: null,
                freshness_seconds: null,
                known: [],
            },
        ],
        ...parts,
    });

    it('is loading until it is worked out', async () => {
        const page = await render(HealthPage, { health: undefined });

        expect(page.html).toContain('aria-busy="true"');
    });

    it('says there is nothing watched when there is not', async () => {
        const page = await render(HealthPage, { health: health({ connections: [] }) });

        expect(page.text).toContain('Belum ada sambungan yang dipantau');
    });

    it('tells a connection nobody set up from one that is well', async () => {
        const page = await render(HealthPage, { health: health() });

        expect(page.text).toContain('Webhook platform');
        expect(page.text).toContain('Sehat');
        expect(page.text).toContain('Langganan webhook');
        expect(page.text).toContain('Belum dikonfigurasi');
    });

    it('says when it was worked out', async () => {
        const page = await render(HealthPage, { health: health() });

        expect(page.text).toContain('Dihitung saat halaman dibuka');
    });

    it('says what went wrong', async () => {
        inertia.errors = { health: 'Kesehatan belum dapat dibaca.' };
        const page = await render(HealthPage, { health: undefined });

        expect(page.html).toContain('role="alert"');
    });

    it('tells someone who does not manage integrations', async () => {
        inertia.can = {};
        const page = await render(HealthPage, { health: health() });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Webhook platform');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(HealthPage, { health: health() });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="ringkasan"');
        expect(page.html).toContain('data-tour="sambungan"');
    });
});

describe('the incidents', () => {
    const incident = (parts: Partial<Incident> = {}): Incident => ({
        id: 7,
        kind: 'manual',
        severity: 'S2',
        title: 'Webhook gudang gagal',
        reference: null,
        status: 'open',
        automatic: false,
        opened_at: '2026-12-14T05:00:00Z',
        responded_at: null,
        mitigated_at: null,
        mitigation: null,
        resolved_at: null,
        resolution: null,
        opened_by: 'Sari Wijaya',
        responded_by: null,
        resolved_by: null,
        clock: { respond: null, restore: null },
        ...parts,
    });
    const none: SlaTarget[] = (['S1', 'S2', 'S3', 'S4'] as const).map((severity) => ({
        severity,
        respond_minutes: null,
        restore_minutes: null,
    }));

    it('is loading until the list comes', async () => {
        const page = await render(Incidents, { targets: none, incidents: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).not.toContain('Belum ada insiden');
    });

    it('says there is none', async () => {
        const page = await render(Incidents, { targets: none, incidents: [] });

        expect(page.text).toContain('Belum ada insiden');
        expect(page.text).toContain('Buka insiden');
    });

    it('lists them, and offers each its next step', async () => {
        const page = await render(Incidents, { targets: none, incidents: [incident()] });

        expect(page.text).toContain('Webhook gudang gagal');
        expect(page.text).toContain('Akui');
        expect(page.html).toContain('data-tour="insiden"');
    });

    it('names who opened it, who took it up and who closed it, and never an account number', async () => {
        const page = await render(Incidents, {
            targets: none,
            incidents: [
                incident({
                    status: 'resolved',
                    opened_by: 'Sari Wijaya',
                    responded_by: 'Budi Hartono',
                    resolved_by: 'Akun sudah dihapus',
                }),
            ],
        });

        expect(page.text).toContain('Dibuka oleh Sari Wijaya');
        expect(page.text).toContain('Diakui oleh Budi Hartono');
        expect(page.text).toContain('Diselesaikan oleh Akun sudah dihapus');
        expect(page.html).not.toMatch(/sub-|user_id|opened_by_sub/);
    });

    it('says the system opened it when no person did, beside the sign of it', async () => {
        const page = await render(Incidents, {
            targets: none,
            incidents: [incident({ automatic: true, opened_by: null, kind: 'dead_letters' })],
        });

        expect(page.text).toContain('Dibuka otomatis karena antrean gagal menumpuk');
        expect(page.text).not.toContain('Dibuka oleh');
        expect(page.text).not.toContain('Diakui oleh');
    });

    it('hides the clock of the service level while no target is agreed, and says why', async () => {
        const page = await render(Incidents, { targets: none, incidents: [incident()] });

        expect(page.text).toContain('Target SLA belum disepakati');
        expect(page.text).not.toContain('Jam SLA');
    });

    it('shows the targets that are agreed', async () => {
        const targets = none.map((target) =>
            target.severity === 'S1' ? { ...target, respond_minutes: 30, restore_minutes: 240 } : target,
        );
        const page = await render(Incidents, { targets, incidents: [] });

        expect(page.text).not.toContain('Target SLA belum disepakati');
        expect(page.html).toContain('value="30"');
        expect(page.html).toContain('value="240"');
    });

    it('says what went wrong', async () => {
        inertia.errors = { incident: 'Insiden itu sudah berpindah keadaan.' };
        const page = await render(Incidents, { targets: none, incidents: [incident()] });

        expect(page.html).toContain('role="alert"');
        expect(page.text).toContain('Insiden itu sudah berpindah keadaan.');
    });

    it('tells someone who does not manage integrations', async () => {
        inertia.can = {};
        const page = await render(Incidents, { targets: none, incidents: [incident()] });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('Webhook gudang gagal');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(Incidents, { targets: none, incidents: [] });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="sla"');
    });

    it('says in the guide what each severity means, and no time', async () => {
        const page = await render(Incidents, { targets: none, incidents: [] });
        const guide = /<ol[^>]*>(.*?)<\/ol>/s.exec(page.html)?.[1] ?? '';

        for (const meaning of [
            'layanan mati total',
            'fungsi utama terganggu',
            'sebagian fungsi terganggu',
            'gangguan kecil',
        ]) {
            expect(guide.toLowerCase(), meaning).toContain(meaning);
        }
        expect(guide.replace(/<[^>]+>/g, ' ')).not.toMatch(/\d+\s*(menit|jam)/i);
    });
});

describe('the content of one failed item', () => {
    const item = (parts: Partial<DeadLetterItem> = {}): DeadLetterItem => ({
        source: 'webhook',
        id: 12,
        event: 'hrms.ats.requisition_opened.v1',
        reference: 'evt-1',
        target: 'Gudang data',
        attempts: 6,
        error: 'Penerima menjawab HTTP 500',
        failed_at: '2026-12-14T05:00:00Z',
        content: { requisition_id: 3, status: 'open', note: '[disembunyikan]' },
        ...parts,
    });
    const props = { source: 'webhook', id: 12 };

    it('is loading until the server has read it', async () => {
        const page = await render(DeadLetter, { ...props, item: undefined });

        expect(page.html).toContain('aria-busy="true"');
        expect(page.text).not.toContain('Disembunyikan');
        expect(page.text).not.toContain('Penerima menjawab HTTP 500');
    });

    it('shows the keys the catalog promises with their values, and says what is withheld', async () => {
        const page = await render(DeadLetter, { ...props, item: item() });

        expect(page.text).toContain('hrms.ats.requisition_opened.v1');
        expect(page.text).toContain('requisition_id');
        expect(page.text).toContain('status');
        expect(page.text).toContain('open');
        expect(page.text).toContain('Disembunyikan');
        expect(page.text).not.toContain('[disembunyikan]');
        expect(page.text).toContain('Penerima menjawab HTTP 500');
    });

    it('says there is nothing it may show, when the catalog promises none of what was sent', async () => {
        const page = await render(DeadLetter, { ...props, item: item({ content: {} }) });

        expect(page.text).toContain('Tidak ada isi yang boleh ditampilkan');
    });

    it('says a body that is not a set of keys is withheld whole', async () => {
        const page = await render(DeadLetter, { ...props, item: item({ content: '[disembunyikan]' }) });

        expect(page.text).toContain('Tidak ada isi yang boleh ditampilkan');
    });

    it('goes back to the queue', async () => {
        const page = await render(DeadLetter, { ...props, item: item() });

        expect(page.html).toContain('href="/integrations/dead-letters"');
    });

    it('tells someone who does not manage integrations, and shows nothing', async () => {
        inertia.can = {};
        const page = await render(DeadLetter, { ...props, item: item() });

        expect(page.text).toContain('Anda tidak punya izin');
        expect(page.text).not.toContain('requisition_id');
    });

    it('guides the reader and has a tour', async () => {
        const page = await render(DeadLetter, { ...props, item: item() });

        expect(page.text).toContain('Cara menggunakan halaman ini');
        expect(page.html).toContain('data-tour="butir"');
        expect(page.html).toContain('data-tour="isi"');
    });
});
