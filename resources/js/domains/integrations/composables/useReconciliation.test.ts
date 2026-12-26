/** Asking for a reconciliation, with the list as a file, and sending again what was lacking. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { useRedelivery, useReconciliationForm } from './useReconciliation';

const sent = vi.hoisted(() => ({
    calls: [] as { verb: string; url: string; data: Record<string, unknown>; forced: boolean }[],
}));

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        useForm: (initial: Record<string, unknown>) => {
            const form: Record<string, unknown> = reactive({
                ...initial,
                errors: {},
                processing: false,
                clearErrors: vi.fn(),
                reset: vi.fn(),
            });
            let shape = (data: Record<string, unknown>) => data;
            form.transform = (change: typeof shape) => {
                shape = change;

                return form;
            };
            const skip = ['transform', 'errors', 'processing', 'clearErrors', 'reset', 'post'];
            form.post = (url: string, options?: { forceFormData?: boolean }) => {
                const data = Object.fromEntries(Object.entries(form).filter(([key]) => !skip.includes(key)));
                sent.calls.push({ verb: 'post', url, data: shape(data), forced: options?.forceFormData === true });
            };

            return form;
        },
    };
});

const limits = { max_ids: 50000, max_bytes: 5 * 1024 * 1024, reported_rows: 100 };

beforeEach(() => {
    sent.calls = [];
});

describe('a run that needs no list', () => {
    it('is sent for the days chosen, which start this month', () => {
        const { form, run } = useReconciliationForm('t-1', '2026-12-14', limits);
        expect(form.from).toBe('2026-12-01');
        expect(form.to).toBe('2026-12-14');
        run('internal');

        expect(sent.calls).toEqual([
            {
                verb: 'post',
                url: '/integrations/reconciliation',
                data: { tenant: 't-1', kind: 'internal', from: '2026-12-01', to: '2026-12-14' },
                forced: false,
            },
        ]);
    });
});

describe('a run against a list', () => {
    it('is sent as a form with the file in it', () => {
        const { form, run } = useReconciliationForm('t-1', '2026-12-14', limits);
        const file = { name: 'daftar.csv', size: 100 } as File;
        form.subscription = '4';
        form.file = file;
        run('list');

        expect(sent.calls).toEqual([
            {
                verb: 'post',
                url: '/integrations/reconciliation',
                data: { tenant: 't-1', kind: 'list', subscription: '4', from: '2026-12-01', to: '2026-12-14', file },
                forced: true,
            },
        ]);
    });

    it('is not sent without a subscription or a file, and says so beside each', () => {
        const { run, problems } = useReconciliationForm('t-1', '2026-12-14', limits);
        run('list');

        expect(problems.value.subscription).toBe('Pilih langganan penerima.');
        expect(problems.value.file).toBe('Pilih berkas daftar ID.');
        expect(sent.calls).toEqual([]);
    });
});

describe('sending again what was lacking', () => {
    it('is a post to the run’s own redelivery', () => {
        const { send } = useRedelivery('t-1');
        send(9);

        expect(sent.calls).toEqual([
            { verb: 'post', url: '/integrations/reconciliation/9/redelivery', data: { tenant: 't-1' }, forced: false },
        ]);
    });
});
