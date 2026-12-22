/** What the cash advance schemas say about months, terms and what an advance waits for. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import { useRequest } from '../composables/useCashAdvance';

import {
    bpsOfPercent,
    estimateOf,
    interestTotal,
    monthOf,
    nextOf,
    percentOf,
    percentText,
    splitOf,
    termsOf,
} from '../schemas/labels';
import CashAdvancePage from './cash-advance/Index.vue';

const sent = vi.hoisted(() => [] as Record<string, unknown>[]);

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, reactive } = await import('vue');
    const nothing = defineComponent({ setup: () => () => null });

    return {
        Head: nothing,
        Link: nothing,
        usePage: () => ({ flash: {}, props: { errors: {} } }),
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

describe('a payroll month', () => {
    it('is named in Indonesian', () => {
        expect(monthOf('2027-01')).toBe('Januari 2027');
        expect(monthOf('2026-12')).toBe('Desember 2026');
    });

    it('is left as it came when it is not one', () => {
        expect(monthOf('segera')).toBe('segera');
        expect(monthOf('2026-13')).toBe('2026-13');
    });
});

describe('the terms', () => {
    it('are said in one sentence with every number', () => {
        const said = termsOf({
            ceiling_months: 3,
            max_tenor: 12,
            max_open: 1,
            min_service_months: 3,
            deduction_percent: 50,
            interest_bps_per_year: 0,
            max_interest_bps: 2400,
        });

        expect(said).toContain('3 kali gaji');
        expect(said).toContain('12 bulan');
        expect(said).toContain('50%');
        expect(said).toContain('Tanpa bunga');
    });

    it('name the rate and when it is fixed when there is one', () => {
        const said = termsOf({
            ceiling_months: 3,
            max_tenor: 12,
            max_open: 1,
            min_service_months: 3,
            deduction_percent: 50,
            interest_bps_per_year: 1250,
            max_interest_bps: 2400,
        });

        expect(said).toContain('Bunga 12,5% per tahun, flat, dikunci saat dicairkan');
        expect(said).not.toContain('Tanpa bunga');
    });
});

describe('flat interest', () => {
    // The same table as the server's `policy_tests`: principal, rate in basis points, months, interest.
    const table: [number, number, number, number][] = [
        [1_000_000, 1200, 3, 30_000],
        [1_000_000, 1200, 12, 120_000],
        [1_000_000, 0, 12, 0],
        [5_000_000, 600, 6, 150_000],
        [2_500_000, 2400, 24, 1_200_000],
        [1_000_001, 1000, 5, 41_667],
        [1_000_000, 1000, 4, 33_333],
        [999_999, 1000, 3, 25_000],
        [10_000, 6, 1, 1],
        [30_000, 6, 1, 2],
        [1_000_000_000_000, 10_000, 60, 5_000_000_000_000],
    ];

    it.each(table)('on %i at %i bps for %i months comes to %i', (principal, bps, tenor, interest) => {
        expect(interestTotal(principal, bps, tenor)).toBe(interest);
    });

    it('is estimated for whoever is about to ask, once the figures are whole numbers', () => {
        expect(estimateOf('1000000', '3', 1200)).toEqual({ interest: 30_000, each: 343_333, total: 1_030_000 });
        expect(estimateOf('1000000', '3', 0)).toBeNull();
        expect(estimateOf('', '3', 1200)).toBeNull();
        expect(estimateOf('1000000', '0', 1200)).toBeNull();
        expect(estimateOf('1.5', '3', 1200)).toBeNull();
    });

    it('is told on the installment only when there is some', () => {
        const plain = splitOf({ amount: 1_000_000, principal: 1_000_000, interest: 0 }).replace(/\u00a0/g, ' ');
        expect(plain).toBe('Rp 1.000.000');
        const split = splitOf({ amount: 343_333, principal: 333_333, interest: 10_000 }).replace(/\u00a0/g, ' ');
        expect(split).toBe('Rp 343.333 (pokok Rp 333.333 + bunga Rp 10.000)');
    });
});

describe('a yearly rate', () => {
    it('is said as a person says it', () => {
        expect(percentOf(1200)).toBe('12%');
        expect(percentOf(1250)).toBe('12,5%');
        expect(percentOf(1205)).toBe('12,05%');
        expect(percentOf(0)).toBe('0%');
        expect(percentText(2400)).toBe('24');
    });

    it('is typed as a percentage and kept in basis points', () => {
        expect(bpsOfPercent('12')).toBe('1200');
        expect(bpsOfPercent('12,5')).toBe('1250');
        expect(bpsOfPercent(' 12.05 ')).toBe('1205');
        expect(bpsOfPercent('')).toBe('');
        // What is no number goes as it came, for the server to refuse.
        expect(bpsOfPercent('dua belas')).toBe('dua belas');
        expect(bpsOfPercent('12,555')).toBe('12,555');
    });
});

describe('what an advance waits for', () => {
    const rows = [
        { period: '2027-01', amount: 100, status: 'deducted' as const },
        { period: '2027-02', amount: 100, status: 'scheduled' as const },
    ];

    it('is finance while it is agreed, and the next month while it is paid back', () => {
        expect(nextOf('approved', [])).toContain('Finance');
        expect(nextOf('active', rows)).toBe('Cicilan berikutnya: Februari 2027.');
    });

    it('is nothing otherwise', () => {
        for (const status of ['pending', 'rejected', 'cancelled', 'settled'] as const) {
            expect(nextOf(status, rows)).toBeNull();
        }
    });
});

describe('a sum typed with thousands dots, as the page shows it', () => {
    it('is sent as the whole number it is', () => {
        const request = useRequest('t-1');
        request.form.principal = 'Rp 1.500.000';
        request.ask();

        expect(sent.at(-1)).toMatchObject({ principal: '1500000' });
    });
});

describe('what may still be borrowed', () => {
    const page = async (available: number | null) => {
        const props = {
            tenant: 't-1',
            linked: true,
            advances: [],
            available,
            book: [],
            policy: {
                ceiling_months: 3,
                max_tenor: 12,
                max_open: 1,
                min_service_months: 3,
                deduction_percent: 50,
                interest_bps_per_year: 0,
                max_interest_bps: 2400,
            },
            outstanding: 0,
            can: { keep: false, policy: false },
        };
        const app = createSSRApp({ render: () => h(CashAdvancePage, props) });

        return (await renderToString(app)).replace(/\u00a0/g, ' ');
    };

    it('is told beside the amount, and the ceiling is said to cover all that is unpaid', async () => {
        const said = await page(6_000_000);

        expect(said).toContain('Masih bisa dipinjam: Rp 6.000.000.');
        expect(said).toContain('dihitung bersama kasbon yang belum lunas');
    });

    it('is left out while it is not known', async () => {
        expect(await page(null)).not.toContain('Masih bisa dipinjam');
    });
});
