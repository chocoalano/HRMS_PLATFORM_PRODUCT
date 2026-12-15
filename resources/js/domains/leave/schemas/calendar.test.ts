import { describe, expect, it } from 'vitest';

import { monthOptions, stretches } from './calendar';

const day = (date: string, label = 'Cuti') => ({ date, label, portion: null, pending: false });

describe('team calendar', () => {
    it('tells days in a row of the same leave as one', () => {
        const told = stretches([day('2026-12-31'), day('2027-01-01'), day('2027-01-04'), day('2027-01-05', 'Sakit')]);

        expect(told.map((one) => [one.from, one.to])).toEqual([
            ['2026-12-31', '2027-01-01'],
            ['2027-01-04', '2027-01-04'],
            ['2027-01-05', '2027-01-05'],
        ]);
    });

    it('offers the months around today, and the one on screen', () => {
        const offered = monthOptions('2025-01', new Date('2026-12-14T02:00:00Z')).map((one) => one.value);

        expect(offered[0]).toBe('2025-01');
        expect(offered).toContain('2026-09');
        expect(offered.at(-1)).toBe('2027-09');
    });
});
