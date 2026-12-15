import { describe, expect, it } from 'vite-plus/test';

import { formatDate, formatNumber } from './format';

describe('format', () => {
    it('writes numbers and dates the Indonesian way', () => {
        expect(formatNumber(12500)).toBe('12.500');
        expect(formatNumber(2.54, { maximumFractionDigits: 1 })).toBe('2,5');
        expect(formatDate('1990-08-17')).toBe('17 Agustus 1990');
    });

    it('leaves what is not a date as it was', () => {
        expect(formatDate('kapan saja')).toBe('kapan saja');
    });
});
