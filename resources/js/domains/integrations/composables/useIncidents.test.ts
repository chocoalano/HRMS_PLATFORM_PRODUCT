/** Opening an incident, taking it through its steps, and agreeing on targets. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { useIncidentForm, useIncidentStep, useSlaTarget } from './useIncidents';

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
            const skip = ['transform', 'errors', 'processing', 'clearErrors', 'reset', 'post', 'put'];
            for (const verb of ['post', 'put']) {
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

beforeEach(() => {
    sent.calls = [];
});

describe('opening an incident', () => {
    it('is sent with its severity, its title, and what it points at', () => {
        const { form, open } = useIncidentForm('t-1');
        form.severity = 'S2';
        form.title = '  Webhook gudang gagal  ';
        form.reference_kind = 'subscription';
        form.reference_id = '4';
        open();

        expect(sent.calls).toEqual([
            {
                verb: 'post',
                url: '/integrations/incidents',
                data: {
                    tenant: 't-1',
                    severity: 'S2',
                    title: 'Webhook gudang gagal',
                    reference_kind: 'subscription',
                    reference_id: '4',
                },
            },
        ]);
    });

    it('is not sent without a title', () => {
        const { open, problems } = useIncidentForm('t-1');
        open();

        expect(problems.value.title).toBe('Isi judul insiden.');
        expect(sent.calls).toEqual([]);
    });
});

describe('the steps of an incident', () => {
    it('is taken up with no more than the press of a button', () => {
        const { acknowledge } = useIncidentStep('t-1');
        acknowledge(7);

        expect(sent.calls).toEqual([
            { verb: 'post', url: '/integrations/incidents/7/acknowledgement', data: { tenant: 't-1' } },
        ]);
    });

    it('is held back or closed only with a note', () => {
        const { asking, ask, note, submit, problem } = useIncidentStep('t-1');
        ask('mitigate', 7);
        expect(asking.value).toEqual({ step: 'mitigate', id: 7 });
        note.value = '  ';
        submit();

        expect(problem.value).toBe('Isi catatannya.');
        expect(sent.calls).toEqual([]);

        note.value = '  Penerima dialihkan ke alamat cadangan  ';
        submit();
        expect(sent.calls).toEqual([
            {
                verb: 'post',
                url: '/integrations/incidents/7/mitigation',
                data: { tenant: 't-1', note: 'Penerima dialihkan ke alamat cadangan' },
            },
        ]);
        expect(asking.value).toBeNull();
    });

    it('is closed at its own address', () => {
        const { ask, note, submit } = useIncidentStep('t-1');
        ask('resolve', 7);
        note.value = 'Penerima pulih';
        submit();

        expect(sent.calls[0]?.url).toBe('/integrations/incidents/7/resolution');
    });
});

describe('a target of the service level', () => {
    it('is sent to its severity, and what is left empty is sent as none', () => {
        const { form, save } = useSlaTarget('t-1', { severity: 'S1', respond_minutes: 30, restore_minutes: null });
        expect(form.respond_minutes).toBe('30');
        expect(form.restore_minutes).toBe('');
        form.restore_minutes = '240';
        save();

        expect(sent.calls).toEqual([
            {
                verb: 'put',
                url: '/integrations/sla-targets/S1',
                data: { tenant: 't-1', respond_minutes: 30, restore_minutes: 240 },
            },
        ]);

        sent.calls = [];
        form.respond_minutes = '';
        form.restore_minutes = '';
        save();
        expect(sent.calls[0]?.data).toEqual({ tenant: 't-1', respond_minutes: null, restore_minutes: null });
    });

    it('is not sent when the minutes are not a whole number in range', () => {
        const { form, save, problems } = useSlaTarget('t-1', {
            severity: 'S3',
            respond_minutes: null,
            restore_minutes: null,
        });
        form.respond_minutes = '0';
        save();

        expect(problems.value.respond_minutes).toBe('Isi menit antara 1 dan 525.600, atau kosongkan.');
        expect(sent.calls).toEqual([]);
    });
});
