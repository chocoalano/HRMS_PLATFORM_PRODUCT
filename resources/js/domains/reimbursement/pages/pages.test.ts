/** What the reimbursement schemas say about limits and what a claim waits for. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { useCategories, useClaim } from '../composables/useReimbursement';

import {
    agreedLessOf,
    gapOver,
    limitsOf,
    payoutOf,
    proposalOf,
    readingOf,
    statusLabels,
    withoutReading,
    worthOf,
} from '../schemas/labels';
import type { Category } from '../types';

const category: Category = {
    id: 1,
    name: 'Transport',
    per_claim: 500000,
    per_month: 1000000,
    per_year: null,
    needs_receipt: true,
    taxable: false,
    min_service_months: 0,
    archived: false,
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

describe('the limits of a category', () => {
    it('are named in rupiah, the ones that exist only', () => {
        const spoken = limitsOf(category).replace(/ /g, ' ');

        expect(spoken).toContain('500.000 per klaim');
        expect(spoken).toContain('1.000.000 per bulan');
        expect(spoken).not.toContain('per tahun');
    });

    it('say so when there are none', () => {
        expect(limitsOf({ ...category, per_claim: null, per_month: null })).toBe('Tanpa batas');
    });
});

describe('what an approved claim waits for', () => {
    it('is payroll when a period carries it, and payment otherwise', () => {
        expect(payoutOf('approved', true)).toContain('periode payroll');
        expect(payoutOf('approved', false)).toBe('Menunggu dibayar.');
    });

    it('is nothing once paid, turned down, or still being asked', () => {
        for (const status of ['paid', 'rejected', 'pending', 'cancelled'] as const) {
            expect(payoutOf(status, false)).toBeNull();
        }
        expect(statusLabels.paid).toBe('Dibayar');
    });
});

describe('a claim agreed to for less than was asked', () => {
    const asked = { amount: 400000, approved_amount: 300000, status: 'approved' as const };

    it('is worth what was agreed to, and says both sums', () => {
        expect(worthOf(asked)).toBe(300000);
        const said = (agreedLessOf(asked) ?? '').replace(/\u00a0/g, ' ');
        expect(said).toBe('Disetujui Rp 300.000 dari Rp 400.000');
    });

    it('is worth what was asked until an approver says, and says nothing when agreed in full', () => {
        expect(worthOf({ amount: 400000, approved_amount: null })).toBe(400000);
        expect(agreedLessOf({ amount: 400000, approved_amount: null, status: 'pending' })).toBeNull();
        expect(agreedLessOf({ amount: 400000, approved_amount: 400000, status: 'approved' })).toBeNull();
    });

    it('says "so far" while a later turn is still to answer, and nothing once turned down', () => {
        expect(agreedLessOf({ ...asked, status: 'pending' })).toContain('Sejauh ini disetujui');
        expect(agreedLessOf({ ...asked, status: 'rejected' })).toBeNull();
        expect(agreedLessOf({ ...asked, status: 'cancelled' })).toBeNull();
    });
});

describe('a receipt that was read', () => {
    const read = {
        status: 'read',
        merchant: 'Toko Maju',
        date: '2026-12-10',
        total: 125000,
        confidence: 0.93,
    } as const;

    it('is told in a line, with how sure the reader is', () => {
        const line = readingOf(read).replace(/ /g, ' ');

        expect(line).toContain('Toko Maju');
        expect(line).toContain('125.000');
        expect(line).toContain('keyakinan 93%');
    });

    it('proposes only what it found, and as text the form takes', () => {
        expect(proposalOf(read)).toEqual({ amount: '125000', expense_date: '2026-12-10' });
        expect(proposalOf({ status: 'read', merchant: 'Toko' })).toEqual({});
        expect(proposalOf({ status: 'read', total: 0 })).toEqual({});
    });

    it('says why there is none, each time with the claim still possible', () => {
        expect(withoutReading(read)).toBeNull();
        expect(withoutReading({ status: 'disabled' })).toContain('belum diaktifkan');
        expect(withoutReading({ status: 'failed' })).toContain('tetap bisa diajukan');
        expect(withoutReading({ status: 'nothing' })).toContain('Tidak ada');
    });

    it('warns at a gap over one percent and not at one percent', () => {
        expect(gapOver(101000, 100000)).toBe(false);
        expect(gapOver(101001, 100000)).toBe(true);
        expect(gapOver(98999, 100000)).toBe(true);
    });
});

describe('sums typed with thousands dots, as the page shows them', () => {
    it('are sent as whole numbers, for a claim and for the limits of a category', () => {
        const claim = useClaim('t-1');
        claim.form.amount = '1.500.000';
        claim.ask();
        expect(sent.at(-1)).toMatchObject({ amount: '1500000' });

        const categories = useCategories('t-1');
        categories.form.per_claim = 'Rp 500.000';
        categories.form.per_year = '6.000.000';
        categories.save();
        expect(sent.at(-1)).toMatchObject({ per_claim: '500000', per_year: '6000000' });
        expect(sent.at(-1)).not.toHaveProperty('per_month');
    });
});
