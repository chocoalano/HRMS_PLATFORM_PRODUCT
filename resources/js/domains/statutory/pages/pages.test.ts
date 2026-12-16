/** What the statutory schemas say: the kinds the server sends, and the months a holiday can be paid in. */
import { describe, expect, it } from 'vite-plus/test';

import {
    codeHint,
    contributionLabels,
    isRupiahKind,
    kindLabels,
    monthOptions,
    plainKinds,
    spokenMonth,
    statutoryDisclaimer,
    tableKinds,
} from '../schemas/labels';

describe('the rates', () => {
    it('are named for every kind the server sends', () => {
        expect(Object.keys(kindLabels)).toHaveLength(18);
        expect([...plainKinds, ...tableKinds].sort()).toEqual(Object.keys(kindLabels).sort());
    });

    it('list the new rules as percentages a person can add, and the loan cost of fund as off until entered', () => {
        for (const kind of ['no_tax_id_surcharge', 'art26', 'loan_cost_of_fund'] as const) {
            expect(plainKinds).toContain(kind);
            expect(isRupiahKind(kind)).toBe(false);
        }
    });

    it('tell a limit in rupiah from a percentage', () => {
        expect(isRupiahKind('jp_cap')).toBe(true);
        expect(isRupiahKind('ptkp')).toBe(true);
        expect(isRupiahKind('jht_employee')).toBe(false);
    });

    it('say what code a kind takes', () => {
        expect(codeHint('jkk')).toContain('1 sampai 5');
        expect(codeHint('ter')).toContain('A, B, atau C');
    });

    it('name the contributions an employee can be left out of', () => {
        expect(Object.keys(contributionLabels)).toEqual(['health', 'jht', 'jp', 'jkk', 'jkm']);
    });

    it('are never given as more than the application keeps', () => {
        expect(statutoryDisclaimer).toContain('bukan dokumen DJP');
        expect(statutoryDisclaimer).toContain('konsultan pajak');
    });
});

describe('the months a holiday is paid in', () => {
    it('are spoken in Indonesian', () => {
        expect(spokenMonth('2026-11')).toBe('November 2026');
    });

    it('run from a year behind to half a year ahead, in order, with the one on the screen', () => {
        const options = monthOptions('2026-11');

        expect(options[0].value).toBe('2025-11');
        expect(options.at(-1)?.value).toBe('2027-05');
        expect(options.some((one) => one.value === '2026-11')).toBe(true);
        expect(options.map((one) => one.value)).toEqual(options.map((one) => one.value).sort());
    });
});
