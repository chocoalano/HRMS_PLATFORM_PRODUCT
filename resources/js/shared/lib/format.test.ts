import { afterEach, describe, expect, it } from 'vite-plus/test';

import {
    DEFAULT_TIME_ZONE,
    formatDateTime,
    formatDate,
    formatNumber,
    instantInZone,
    monthChoices,
    setTimeZone,
    timeZone,
    todayInZone,
    zoneAbbreviation,
    zonedParts,
} from './format';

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

describe('the company clock', () => {
    afterEach(() => setTimeZone(DEFAULT_TIME_ZONE));

    it('reads a moment by the company zone, not the browser or UTC', () => {
        // 23:30 UTC is 06:30 the next day in Jakarta, 07:30 in Makassar and 08:30 in Jayapura.
        const night = new Date('2026-12-16T23:30:00Z');
        expect(todayInZone(night, 'UTC')).toBe('2026-12-16');
        expect(todayInZone(night, 'Asia/Jakarta')).toBe('2026-12-17');
        expect(todayInZone(night, 'Asia/Makassar')).toBe('2026-12-17');
        expect(todayInZone(night, 'Asia/Jayapura')).toBe('2026-12-17');
        expect(todayInZone(new Date('2026-12-16T16:59:59Z'), 'Asia/Jakarta')).toBe('2026-12-16');
        expect(todayInZone(new Date('2026-12-16T17:00:00Z'), 'Asia/Jakarta')).toBe('2026-12-17');
        expect(todayInZone(new Date('2026-12-16T17:30:00Z'), 'Asia/Jayapura')).toBe('2026-12-17');
        expect(todayInZone(new Date('2026-12-17T07:59:59Z'), 'America/Los_Angeles')).toBe('2026-12-16');
    });

    it('turns the month and the year by it', () => {
        expect(todayInZone(new Date('2026-12-31T23:00:00Z'), 'Asia/Jakarta')).toBe('2027-01-01');
        expect(todayInZone(new Date('2026-12-31T23:00:00Z'), 'America/Los_Angeles')).toBe('2026-12-31');
        expect(todayInZone(new Date('2028-02-28T17:00:00Z'), 'Asia/Jakarta')).toBe('2028-02-29');
        expect(todayInZone(new Date('2027-02-28T17:00:00Z'), 'Asia/Jakarta')).toBe('2027-03-01');
        const values = (now: string) => monthChoices('2026-12', new Date(now)).map((one) => one.value);
        setTimeZone('Asia/Jakarta');
        expect(values('2026-11-30T20:00:00Z')[0]).toBe('2026-12');
        setTimeZone('America/Los_Angeles');
        expect(values('2026-11-30T20:00:00Z')[0]).toBe('2026-11');
        expect(zonedParts(new Date('2026-11-30T20:00:00Z'))).toMatchObject({
            year: 2026,
            month: 11,
            day: 30,
            hour: 12,
        });
    });

    it('writes a moment with the zone it is in', () => {
        const night = '2026-12-16T23:30:00Z';
        expect(formatDateTime(night)).toBe('17 Des 2026, 06.30 WIB');
        setTimeZone('Asia/Makassar');
        expect(formatDateTime(night)).toBe('17 Des 2026, 07.30 WITA');
        setTimeZone('Asia/Jayapura');
        expect(formatDateTime(night)).toBe('17 Des 2026, 08.30 WIT');
        setTimeZone('Asia/Singapore');
        expect(formatDateTime(night)).toBe('17 Des 2026, 07.30 UTC+8');
        expect(formatDateTime('belum')).toBe('belum');
    });

    it('keeps the last zone it was told, and ignores a name it does not know', () => {
        expect(timeZone()).toBe('Asia/Jakarta');
        setTimeZone('Asia/Makassar');
        expect(timeZone()).toBe('Asia/Makassar');
        setTimeZone('Mars/Olympus');
        setTimeZone(undefined);
        setTimeZone(null);
        expect(timeZone()).toBe('Asia/Makassar');
    });

    it('turns a date and time on the company clock into one instant, and back', () => {
        expect(instantInZone('2027-01-01', '00:00', 'Asia/Jakarta').toISOString()).toBe('2026-12-31T17:00:00.000Z');
        expect(instantInZone('2026-12-16', '08:00', 'Asia/Jayapura').toISOString()).toBe('2026-12-15T23:00:00.000Z');
        expect(instantInZone('2026-03-08', '12:00', 'America/New_York').toISOString()).toBe('2026-03-08T16:00:00.000Z');
        expect(instantInZone('2026-12-08', '12:00', 'America/New_York').toISOString()).toBe('2026-12-08T17:00:00.000Z');
        const back = zonedParts(instantInZone('2026-12-16', '08:30', 'Asia/Makassar'), 'Asia/Makassar');
        expect([back.year, back.month, back.day, back.hour, back.minute]).toEqual([2026, 12, 16, 8, 30]);
    });

    it("names Indonesia's zones and gives an offset for the rest", () => {
        const at = new Date('2026-12-16T00:00:00Z');
        expect(zoneAbbreviation(at, 'Asia/Jakarta')).toBe('WIB');
        expect(zoneAbbreviation(at, 'Asia/Pontianak')).toBe('WIB');
        expect(zoneAbbreviation(at, 'Asia/Makassar')).toBe('WITA');
        expect(zoneAbbreviation(at, 'Asia/Jayapura')).toBe('WIT');
        expect(zoneAbbreviation(at, 'Asia/Kolkata')).toBe('UTC+5:30');
    });
});
