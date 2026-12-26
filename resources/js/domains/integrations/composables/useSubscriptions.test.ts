/** Registering a receiver: each act is one request, with the tenant the page was opened for. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import type { SecretRules, Subscription } from '../types';
import { useSecretRotation, useSubscriptionForm, useSubscriptionSwitch } from './useSubscriptions';

const sent = vi.hoisted(() => ({ calls: [] as { verb: string; url: string; data: Record<string, unknown> }[] }));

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
            const skip = ['transform', 'errors', 'processing', 'clearErrors', 'reset', 'post', 'put', 'delete'];
            for (const verb of ['post', 'put', 'delete']) {
                form[verb] = (url: string, options?: { onSuccess?: () => void }) => {
                    const data = Object.fromEntries(Object.entries(form).filter(([key]) => !skip.includes(key)));
                    sent.calls.push({ verb, url, data: shape(data) });
                    options?.onSuccess?.();
                };
            }

            return form;
        },
    };
});

const rules: SecretRules = {
    env_prefix: 'HRMS_INTEGRATION_',
    min_length: 24,
    max_length: 200,
    max_patterns: 20,
    max_subscriptions: 20,
};

const saved: Subscription = {
    id: 4,
    name: 'Gudang data',
    url: 'https://penerima.example.test/hook',
    patterns: ['hrms.employee.*'],
    secret_kind: 'env',
    secret_reference: 'env:HRMS_INTEGRATION_ERP',
    active: true,
    failures: 0,
    rotated_at: null,
    created_at: '2026-12-14T02:00:00Z',
    data_classes: ['operational'],
    free_text_events: [],
    secret_stale: false,
};

beforeEach(() => {
    sent.calls = [];
});

describe('a new subscription', () => {
    it('is sent with its tenant, its patterns, and its secret as it was typed', () => {
        const { form, secret, save } = useSubscriptionForm('t-1', rules, null);
        form.name = 'Gudang data';
        form.url = 'https://penerima.example.test/hook';
        form.patterns = ['hrms.employee.*'];
        secret.text = 'rahasia-langganan-webhook-000001';
        save();

        expect(sent.calls).toEqual([
            {
                verb: 'post',
                url: '/integrations/subscriptions',
                data: {
                    tenant: 't-1',
                    name: 'Gudang data',
                    url: 'https://penerima.example.test/hook',
                    patterns: ['hrms.employee.*'],
                    everything: false,
                    secret: 'rahasia-langganan-webhook-000001',
                },
            },
        ]);
    });

    it('may name a variable instead, and the name is sent as a reference', () => {
        const { form, secret, save } = useSubscriptionForm('t-1', rules, null);
        form.name = 'ERP';
        form.url = 'https://erp.example.test/hook';
        form.patterns = ['hrms.payroll.*'];
        secret.mode = 'env';
        secret.text = 'HRMS_INTEGRATION_ERP';
        save();

        expect(sent.calls[0]?.data.secret).toBe('env:HRMS_INTEGRATION_ERP');
    });

    it('is not sent with a secret that is too short or a variable of the application, and says so', () => {
        const { form, secret, save, problems } = useSubscriptionForm('t-1', rules, null);
        form.name = 'ERP';
        form.url = 'https://erp.example.test/hook';
        form.patterns = ['hrms.payroll.*'];
        secret.text = 'pendek';
        save();
        expect(problems.value.secret).toBe('Rahasia paling sedikit 24 karakter.');

        secret.mode = 'env';
        secret.text = 'APP_KEY';
        save();
        expect(problems.value.secret).toBe('Nama variabel harus berawalan HRMS_INTEGRATION_.');
        expect(sent.calls).toEqual([]);
    });

    it('asks for everything only when it was agreed to, and sends that it was', () => {
        const { form, secret, confirmed, save, problems } = useSubscriptionForm('t-1', rules, null);
        form.name = 'Semua';
        form.url = 'https://semua.example.test/hook';
        form.patterns = ['*'];
        secret.text = 'rahasia-langganan-webhook-000001';
        save();
        expect(problems.value.everything).toContain('Setujui dulu');
        expect(sent.calls).toEqual([]);

        confirmed.value = true;
        save();
        expect(sent.calls[0]?.data.everything).toBe(true);
    });
});

describe('a subscription that is changed', () => {
    it('starts as it was saved and is sent to its own address, without a secret', () => {
        const { form, save } = useSubscriptionForm('t-1', rules, saved);
        expect(form.name).toBe('Gudang data');
        expect(form.patterns).toEqual(['hrms.employee.*']);
        form.url = 'https://baru.example.test/hook';
        save();

        expect(sent.calls).toEqual([
            {
                verb: 'put',
                url: '/integrations/subscriptions/4',
                data: {
                    tenant: 't-1',
                    name: 'Gudang data',
                    url: 'https://baru.example.test/hook',
                    patterns: ['hrms.employee.*'],
                    everything: false,
                },
            },
        ]);
    });
});

describe('switching a subscription', () => {
    it('on is a post to its activation, and off is a delete of it', () => {
        const { set } = useSubscriptionSwitch('t-1');
        set(4, true);
        set(4, false);

        expect(sent.calls).toEqual([
            { verb: 'post', url: '/integrations/subscriptions/4/activation', data: { tenant: 't-1' } },
            { verb: 'delete', url: '/integrations/subscriptions/4/activation', data: { tenant: 't-1' } },
        ]);
    });
});

describe('rotating the secret', () => {
    it('sends the new secret to the subscription, and nothing when it is too short', () => {
        const { secret, rotate, problem } = useSecretRotation('t-1', rules);
        secret.text = 'pendek';
        rotate(4);
        expect(problem.value).toBe('Rahasia paling sedikit 24 karakter.');
        expect(sent.calls).toEqual([]);

        secret.text = 'rahasia-baru-yang-cukup-panjang-2';
        rotate(4);
        expect(sent.calls).toEqual([
            {
                verb: 'put',
                url: '/integrations/subscriptions/4/secret',
                data: { tenant: 't-1', secret: 'rahasia-baru-yang-cukup-panjang-2' },
            },
        ]);
    });

    it('may rotate to a variable', () => {
        const { secret, rotate } = useSecretRotation('t-1', rules);
        secret.mode = 'env';
        secret.text = 'HRMS_INTEGRATION_ERP';
        rotate(4);

        expect(sent.calls[0]?.data.secret).toBe('env:HRMS_INTEGRATION_ERP');
    });
});
