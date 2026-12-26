/** Sending again and setting aside: each asks to be confirmed, and setting aside asks for the reason. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import type { DeadLetter } from '../types';
import { useDeadLetterActions } from './useDeadLetters';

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
                form[verb] = (url: string, options?: { onSuccess?: () => void; onFinish?: () => void }) => {
                    const data = Object.fromEntries(Object.entries(form).filter(([key]) => !skip.includes(key)));
                    sent.calls.push({ verb, url, data: shape(data) });
                    options?.onSuccess?.();
                    options?.onFinish?.();
                };
            }

            return form;
        },
    };
});

const letter = (parts: Partial<DeadLetter> = {}): DeadLetter => ({
    source: 'webhook',
    id: 12,
    event: 'hrms.employee.created.v1',
    reference: 'e-1',
    target: null,
    attempts: 6,
    error: null,
    failed_at: '2026-12-14T05:00:00Z',
    ...parts,
});

beforeEach(() => {
    sent.calls = [];
});

describe('sending an item again', () => {
    it('sends nothing until the person has been asked and said yes', () => {
        const { asking, ask, resend } = useDeadLetterActions('t-1');
        ask('resend', letter());

        expect(asking.value).toEqual({ kind: 'resend', letter: letter() });
        expect(sent.calls).toEqual([]);

        resend();
        expect(sent.calls).toEqual([
            { verb: 'post', url: '/integrations/dead-letters/webhook/12/resend', data: { tenant: 't-1' } },
        ]);
        expect(asking.value).toBeNull();
    });

    it('does nothing when no item is being asked about', () => {
        const { resend } = useDeadLetterActions('t-1');
        resend();

        expect(sent.calls).toEqual([]);
    });

    it('sends several of one source together, and not more than a hundred', () => {
        const { resendMany, bulkProblem } = useDeadLetterActions('t-1');
        resendMany('inbox', [3, 4]);
        expect(sent.calls).toEqual([
            { verb: 'post', url: '/integrations/dead-letters/inbox/resends', data: { tenant: 't-1', items: [3, 4] } },
        ]);

        sent.calls = [];
        resendMany(
            'inbox',
            Array.from({ length: 101 }, (_, number) => number + 1),
        );
        expect(bulkProblem.value).toBe('Paling banyak 100 butir sekali kirim.');
        expect(sent.calls).toEqual([]);

        resendMany('inbox', []);
        expect(bulkProblem.value).toBe('Pilih butir yang akan dikirim ulang.');
    });
});

describe('setting an item aside', () => {
    it('needs a reason, and says so beside the field when there is none', () => {
        const { ask, discard, problems, reason } = useDeadLetterActions('t-1');
        ask('discard', letter());
        reason.value = '   ';
        discard();

        expect(problems.value.reason).toBe('Isi alasan membuangnya.');
        expect(sent.calls).toEqual([]);
    });

    it('is sent with the reason, as a delete of the item, and asks no more after it', () => {
        const { asking, ask, discard, reason } = useDeadLetterActions('t-1');
        ask('discard', letter({ source: 'outbox', id: 3 }));
        reason.value = '  Penerima sudah dinonaktifkan  ';
        discard();

        expect(sent.calls).toEqual([
            {
                verb: 'delete',
                url: '/integrations/dead-letters/outbox/3',
                data: { tenant: 't-1', reason: 'Penerima sudah dinonaktifkan' },
            },
        ]);
        expect(asking.value).toBeNull();
        expect(reason.value).toBe('');
    });

    it('takes a reason of 500 characters and no more', () => {
        const { ask, discard, problems, reason } = useDeadLetterActions('t-1');
        ask('discard', letter());
        reason.value = 'x'.repeat(501);
        discard();

        expect(problems.value.reason).toBe('Alasan paling banyak 500 karakter.');
        expect(sent.calls).toEqual([]);
    });
});
