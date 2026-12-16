import { describe, expect, it } from 'vite-plus/test';

import {
    bpa1Map,
    checkWithTaxOffice,
    columnMap,
    columnMaps,
    FILING_LIMITS,
    filingSteps,
    SOURCES_READ_ON,
    sources,
} from './filing';

/** The columns of the file, as `statutory::SLIP_COLUMNS` writes them. */
const FILE_COLUMNS = [
    'Tahun pajak',
    'Nomor karyawan',
    'Nama',
    'NPWP',
    'NIK',
    'Status PTKP',
    'Penghasilan bruto setahun',
    'Biaya jabatan',
    'Iuran pensiun dan hari tua',
    'Penghasilan neto',
    'PTKP',
    'Penghasilan kena pajak',
    'PPh 21 terutang setahun',
    'PPh 21 dipotong setahun',
    'Catatan',
];

describe('the guide to filing', () => {
    it('maps the file made for the BPA1 template in the template order, and says which columns are not the template', () => {
        const first = bpa1Map[0]?.column ?? '';
        const last = bpa1Map[bpa1Map.length - 1]?.column ?? '';

        expect(first).toBe('Pemberi Kerja Selanjutnya');
        expect(last).toContain('Bukan kolom templat');
        expect(columnMaps.map((group) => group.id)).toEqual(['bpa1', 'a1']);
        // What HRMS cannot know is said as such, not given a value.
        const blank = bpa1Map.filter((one) => one.fills === 'none').map((one) => one.column);
        expect(blank).toContain('No. Paspor');
        expect(blank).toContain('Zakat/Sumbangan Keagamaan');
        // What the template computes or that needs a decision is for the tax office, not guessed.
        const ask = bpa1Map.filter((one) => one.fills === 'ask').map((one) => one.column);
        expect(ask).toContain('Kode Objek Pajak');
        expect(ask).toContain('PPh Pasal 21');
    });

    it('maps every column of the file, in its order, and none that the file does not have', () => {
        expect(columnMap.map((one) => one.column)).toEqual(FILE_COLUMNS);
    });

    it('says what HRMS is not: no link to the tax office, no credentials, no official document', () => {
        const said = FILING_LIMITS.join(' ');

        expect(said).toContain('tidak terhubung ke DJP');
        expect(said).toContain('tidak menyimpan');
        expect(said).toContain('bukan dokumen resmi DJP');
        expect(said).toContain('Coretax');
    });

    it('leaves a person, not HRMS, to sign in, sign and send', () => {
        const done = filingSteps.filter((step) => step.who === 'tax-office').map((step) => step.text);

        expect(done.length).toBeGreaterThan(0);
        expect(
            filingSteps.some((step) => step.who === 'hrms' && /unggah|menyetor|menandatangani/.test(step.text)),
        ).toBe(false);
    });

    it('marks what was not settled from an official source for the tax office to confirm', () => {
        const unsure = columnMap.filter((one) => one.fills === 'ask');

        expect(unsure.map((one) => one.column)).toContain('PPh 21 dipotong setahun');
        expect(checkWithTaxOffice.length).toBeGreaterThan(5);
    });

    it('gives each source an address and the day it was read', () => {
        expect(SOURCES_READ_ON).toBe('16 Desember 2026');
        for (const one of sources) {
            expect(one.address).toMatch(/^https:\/\//);
        }
        expect(sources.some((one) => one.kind === 'sekunder')).toBe(true);
    });
});
