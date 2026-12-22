import { describe, expect, it, vi } from 'vite-plus/test';
import { useDecision } from './useDecision';

type Options = { onError: () => void; onFinish: () => void };

/** A form whose answer is refused, the way the server does it, with the reason on the form. */
const inertia = vi.hoisted(() => ({ reason: 'Tulis alasan penolakan.', sent: {} as Record<string, unknown> }));

vi.mock('@inertiajs/vue3', () => ({
    useForm: (data: Record<string, unknown>) => {
        let shape = (sent: Record<string, unknown>) => sent;
        const form = {
            ...data,
            errors: {} as Record<string, string>,
            transform(next: typeof shape) {
                shape = next;

                return form;
            },
            put(_address: string, options: Options) {
                inertia.sent = shape({ ...form });
                form.errors = { note: inertia.reason };
                options.onError();
                options.onFinish();
            },
        };

        return form;
    },
}));

describe('useDecision', () => {
    it('says why an answer was refused under that request alone', () => {
        const { decide, refusalFor } = useDecision('maju-jaya');

        decide('/approvals/1', false);

        expect(refusalFor('/approvals/1')).toBe('Tulis alasan penolakan.');
        expect(refusalFor('/approvals/2')).toBeUndefined();
    });

    it('forgets the refusal when the next answer is given', () => {
        const { decide, refusalFor } = useDecision('maju-jaya');
        decide('/approvals/1', false);

        inertia.reason = 'Jumlah melebihi ajuan.';
        decide('/approvals/2', true);

        expect(refusalFor('/approvals/1')).toBeUndefined();
        expect(refusalFor('/approvals/2')).toBe('Jumlah melebihi ajuan.');
    });

    it('sends an agreed sum typed with thousands dots as the whole number it is', () => {
        const { decide, amounts } = useDecision('maju-jaya');
        amounts.value['/approvals/1'] = 'Rp 750.000';

        decide('/approvals/1', true);

        expect(inertia.sent.approved_amount).toBe('750000');
    });
});
