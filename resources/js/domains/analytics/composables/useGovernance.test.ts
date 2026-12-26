/** Keeping the trail: each act is one request, with the tenant the page was opened for. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { useCorrection, useFindingDecision, useHold, useRelease, useRetentionRule } from './useGovernance';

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
            for (const verb of ['post', 'put']) {
                form[verb] = (url: string, options?: { onSuccess?: () => void }) => {
                    const skip = ['transform', 'errors', 'processing', 'clearErrors', 'reset', 'post', 'put'];
                    const data = Object.fromEntries(Object.entries(form).filter(([key]) => !skip.includes(key)));
                    sent.calls.push({ verb, url, data: shape(data) });
                    options?.onSuccess?.();
                };
            }

            return form;
        },
    };
});

beforeEach(() => {
    sent.calls = [];
});

describe('a note beside a row', () => {
    it('is sent to the row, with its kind and its reason', () => {
        const { form, correct } = useCorrection('t-1');
        form.reason = 'Salah ketik nomor';
        correct(7);

        expect(sent.calls).toEqual([
            {
                verb: 'post',
                url: '/audit/trail/7/corrections',
                data: { tenant: 't-1', kind: 'annotation', reason: 'Salah ketik nomor' },
            },
        ]);
    });

    it('is not sent without a reason, and says so beside the field', () => {
        const { form, correct, problems } = useCorrection('t-1');
        form.reason = '  ';
        correct(7);

        expect(sent.calls).toEqual([]);
        expect(problems.value.reason).toBe('Isi alasannya.');
    });
});

describe('a finding', () => {
    it('is acknowledged with the note, to its own address', () => {
        const { form, decide } = useFindingDecision('t-1', 'fnd-1');
        form.note = 'Sudah dicek dengan atasan';
        decide('acknowledge');

        expect(sent.calls).toEqual([
            {
                verb: 'put',
                url: '/audit/anomalies/fnd-1',
                data: { tenant: 't-1', note: 'Sudah dicek dengan atasan', decision: 'acknowledge' },
            },
        ]);
    });

    it('is dismissed the same way, and not without a note', () => {
        const { form, decide, problems } = useFindingDecision('t-1', 'fnd-1');
        decide('dismiss');

        expect(sent.calls).toEqual([]);
        expect(problems.value.note).toBe('Isi catatan penanganan.');
        form.note = 'Pekerjaan rutin';
        decide('dismiss');

        expect(sent.calls[0]!.data).toMatchObject({ decision: 'dismiss', note: 'Pekerjaan rutin' });
    });
});

describe('how long a kind of row is kept', () => {
    it('is sent as a whole number of years for its category', () => {
        const { form, save } = useRetentionRule('t-1', 'security', 7, { min: 5, max: 50 });
        form.years = '9';
        save();

        expect(sent.calls).toEqual([
            { verb: 'put', url: '/audit/retention/security', data: { tenant: 't-1', years: 9 } },
        ]);
    });

    it('is not sent under the floor', () => {
        const { form, save, problem } = useRetentionRule('t-1', 'security', null, { min: 5, max: 50 });
        form.years = '4';
        save();

        expect(sent.calls).toEqual([]);
        expect(problem.value).toBe('Masa simpan paling sedikit 5 tahun.');
    });
});

describe('a legal hold', () => {
    it('is placed with the scope it names and a reason', () => {
        const { form, place } = useHold('t-1', { scope: 'object', object: 'employee:7' });
        form.reason = 'Sengketa PHK';
        place();

        expect(sent.calls).toEqual([
            {
                verb: 'post',
                url: '/audit/retention/holds',
                data: { tenant: 't-1', scope: 'object', object_kind: 'employee', object_id: 7, reason: 'Sengketa PHK' },
            },
        ]);
    });

    it('is not placed without what it keeps, or why', () => {
        const { place, problems } = useHold('t-1', { scope: 'object' });
        place();

        expect(sent.calls).toEqual([]);
        expect(Object.keys(problems.value).sort()).toEqual(['object', 'reason']);
    });

    it('is released with a reason, to its own address', () => {
        const { form, release, problems } = useRelease('t-1');
        release(5);

        expect(sent.calls).toEqual([]);
        expect(problems.value.reason).toBe('Isi alasannya.');
        form.reason = 'Perkara selesai';
        release(5);

        expect(sent.calls).toEqual([
            { verb: 'put', url: '/audit/retention/holds/5', data: { tenant: 't-1', reason: 'Perkara selesai' } },
        ]);
    });
});
