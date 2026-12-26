/** What the integration schemas say about a delivery and a secret. */
import { describe, expect, it } from 'vite-plus/test';

import { deliveryLabels, deliveryTones, randomSecret, readerSummary, SECRET_MIN, testSummary } from '../schemas/labels';

describe('a delivery', () => {
    it('is named for every state, and taken is not acknowledged', () => {
        expect(Object.keys(deliveryLabels)).toEqual(['pending', 'accepted', 'failed', 'cancelled', 'discarded']);
        expect(deliveryLabels.accepted).toBe('Diterima penerima');
        expect(deliveryLabels.accepted).not.toMatch(/diakui/i);
    });

    it('says a delivery set aside by a person is discarded, not called off', () => {
        expect(deliveryLabels.discarded).toBe('Dibuang');
        expect(deliveryLabels.cancelled).toBe('Dibatalkan');
        expect(Object.keys(deliveryTones)).toEqual(Object.keys(deliveryLabels));
    });
});

describe('a secret made here', () => {
    it('is long enough for the server and is not the same twice', () => {
        const [first, second] = [randomSecret(), randomSecret()];

        expect(first.length).toBeGreaterThanOrEqual(SECRET_MIN);
        expect(first).toMatch(/^[A-Za-z0-9]+$/);
        expect(first).not.toBe(second);
    });

    it('uses only the numbers it is given', () => {
        expect(randomSecret((bytes) => bytes.fill(0))).toBe('A'.repeat(40));
    });
});

describe('the last test of the endpoint', () => {
    it('says it was never tried, reached, or turned away', () => {
        expect(testSummary(null, null)).toContain('Belum pernah');
        expect(testSummary(null, '2026-12-14T02:00:00Z')).toContain('tidak terjangkau');
        expect(testSummary(200, '2026-12-14T02:00:00Z')).toContain('berhasil');
        expect(testSummary(503, '2026-12-14T02:00:00Z')).toContain('ditolak');
    });
});

describe('the receipt reader', () => {
    it('says whether files leave the application', () => {
        expect(readerSummary({ enabled: false, provider: 'http_v1' })).toContain('tidak dikirim');
        expect(readerSummary({ enabled: true, provider: 'sandbox' })).toContain('tidak keluar');
        expect(readerSummary({ enabled: true, provider: 'http_v1' })).toContain('dikirim ke layanan');
    });
});
