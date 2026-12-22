/** What the earned wage schemas say about fees, terms and who needs attention. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { usePolicy, useWithdrawing } from '../composables/useEarnedWage';

import {
    attentionOf,
    deductionOf,
    repaymentOf,
    feeOf,
    feeText,
    newKey,
    NOT_A_PROVIDER,
    owedOf,
    repaymentLabels,
    statusLabels,
    termsOf,
} from '../schemas/labels';
import type { Policy } from '../types';

const policy: Policy = {
    enabled: true,
    provider: 'sandbox',
    provider_url: null,
    has_secret: false,
    sandbox: 'paid',
    percent_cap: 50,
    min_amount: 100000,
    max_amount: 2000000,
    max_per_period: 2,
    min_service_months: 3,
    fee_kind: 'percent',
    fee_value: 150,
    fee_bearer: 'employee',
    terms_text: '',
    terms_version: 1,
    declared_at: null,
    declaration_version: null,
};

const sent = vi.hoisted(() => [] as Record<string, unknown>[]);

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        router: {},
        useForm: (fields: Record<string, unknown>) => {
            let shape = (data: Record<string, unknown>) => data;
            const form: Record<string, any> = reactive({
                ...fields,
                errors: {},
                clearErrors: () => {},
                reset: () => {},
                transform(next: typeof shape) {
                    shape = next;

                    return form;
                },
            });
            const send = () => sent.push(shape(Object.fromEntries(Object.keys(fields).map((key) => [key, form[key]]))));
            form.post = send;
            form.put = send;

            return form;
        },
    };
});

describe('the fee', () => {
    it('is worked out as the server does, in basis points and rounded half up', () => {
        expect(feeOf(policy, 1000000)).toBe(15000);
        expect(feeOf(policy, 333)).toBe(5);
        expect(feeOf({ fee_kind: 'fixed', fee_value: 6500 }, 500000)).toBe(6500);
        expect(feeOf({ fee_kind: 'none', fee_value: 9 }, 500000)).toBe(0);
    });

    it('is on top of what pay takes back only when the employee bears it', () => {
        expect(owedOf(policy, 1000000)).toBe(1015000);
        expect(owedOf({ ...policy, fee_bearer: 'company' }, 1000000)).toBe(1000000);
    });

    it('is told in words', () => {
        expect(feeText(policy)).toContain('1,5%');
        expect(feeText(policy)).toContain('karyawan');
        expect(feeText({ ...policy, fee_kind: 'none' })).toBe('Tanpa biaya.');
    });
});

describe('the terms', () => {
    it('name the cap, the sums, the service and that pay takes it back', () => {
        const spoken = termsOf(policy).join(' ').replace(/ /g, ' ');

        expect(spoken).toContain('50%');
        expect(spoken).toContain('100.000');
        expect(spoken).toContain('2.000.000');
        expect(spoken).toContain('3 bulan');
        expect(spoken).toContain('dipotong dari gaji');
    });

    it('say there is no service requirement when there is none', () => {
        expect(termsOf({ ...policy, min_service_months: 0 }).join(' ')).toContain('Tanpa syarat masa kerja');
    });
});

describe('the words', () => {
    it('say every state, and that HRMS holds no money', () => {
        expect(Object.keys(statusLabels)).toEqual(['requested', 'paid', 'failed', 'unknown']);
        expect(Object.keys(repaymentLabels)).toEqual(['open', 'carried', 'deducted', 'failed', 'waived']);
        expect(NOT_A_PROVIDER).toContain('bukan penyedia');
        expect(NOT_A_PROVIDER).toContain('tidak memegang dana');
    });

    it('tell finance what to do about each case that waits', () => {
        expect(attentionOf('failed')).toContain('Tidak dipotong');
        expect(attentionOf('unknown')).toContain('penyedia');
    });

    it('make a new key each time', () => {
        expect(newKey()).not.toBe(newKey());
        expect(newKey(() => 'k')).toBe('k');
    });
});

describe('a withdrawal that was not paid', () => {
    it('is not called refused by the provider, which may never have received it', () => {
        expect(statusLabels.failed).toBe('Tidak dibayarkan');
        expect(attentionOf('failed')).toContain('tidak pernah diterima');
    });

    it('is not taken from pay, while one that may have been paid still is', () => {
        expect(deductionOf({ status: 'failed', owed: 500000 })).toBe('Tidak dipotong');
        expect(deductionOf({ status: 'unknown', owed: 500000 })).toContain('500');
        expect(deductionOf({ status: 'paid', owed: 500000 })).toContain('500');
    });

    it('says what payroll will do with a withdrawal by what is known of it', () => {
        expect(repaymentOf({ status: 'failed', repayment: 'open' })).toBe('Tidak dipotong');
        expect(repaymentOf({ status: 'unknown', repayment: 'open' })).toBe('Dipotong bila terbukti dibayarkan');
        expect(repaymentOf({ status: 'paid', repayment: 'open' })).toBe('Akan dipotong dari gaji');
        expect(repaymentOf({ status: 'paid', repayment: 'deducted' })).toBe('Sudah dipotong');
    });
});

describe('sums typed with thousands dots, as the page shows them', () => {
    it('are sent as whole numbers, for a withdrawal and for the rules', () => {
        const { form, withdraw } = useWithdrawing('t-1', 1);
        form.amount = '1.500.000';
        withdraw();
        expect(sent.at(-1)).toMatchObject({ amount: '1500000' });

        const rules = usePolicy('t-1', { min_amount: 100000, max_amount: 2000000, fee_value: 5000 } as Policy);
        rules.form.min_amount = 'Rp 100.000';
        rules.form.max_amount = '2.000.000';
        rules.form.fee_value = '5.000';
        rules.save();
        expect(sent.at(-1)).toMatchObject({ min_amount: '100000', max_amount: '2000000', fee_value: '5000' });
    });
});
