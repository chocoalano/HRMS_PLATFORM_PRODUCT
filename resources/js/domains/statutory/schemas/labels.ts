import type { ContributionKind, RateKind } from '../types';

export const kindLabels: Record<RateKind, string> = {
    health_employee: 'BPJS Kesehatan, bagian karyawan',
    health_employer: 'BPJS Kesehatan, bagian pemberi kerja',
    health_cap: 'BPJS Kesehatan, batas upah',
    jht_employee: 'JHT, bagian karyawan',
    jht_employer: 'JHT, bagian pemberi kerja',
    jp_employee: 'JP, bagian karyawan',
    jp_employer: 'JP, bagian pemberi kerja',
    jp_cap: 'JP, batas upah',
    jkk: 'JKK, menurut kelas risiko',
    jkm: 'JKM',
    ptkp: 'PTKP, menurut status',
    tax_layer: 'Lapisan tarif PPh 21 (Pasal 17)',
    ter: 'Tabel TER bulanan',
    position_cost: 'Biaya jabatan',
    position_cost_cap: 'Biaya jabatan, batas sebulan',
    no_tax_id_surcharge: 'Tambahan PPh 21 tanpa NPWP/NIK (basis poin dari pajak)',
    art26: 'PPh Pasal 26 final, pegawai subjek pajak luar negeri',
    loan_cost_of_fund: 'Biaya dana perusahaan untuk pinjaman karyawan (per tahun)',
};

/** The kinds one row can be added for; the tables are added by their text. */
export const plainKinds: RateKind[] = [
    'health_employee',
    'health_employer',
    'health_cap',
    'jht_employee',
    'jht_employer',
    'jp_employee',
    'jp_employer',
    'jp_cap',
    'jkk',
    'jkm',
    'ptkp',
    'position_cost',
    'position_cost_cap',
    'no_tax_id_surcharge',
    'art26',
    'loan_cost_of_fund',
];

export const tableKinds: RateKind[] = ['ter', 'tax_layer'];

export const contributionLabels: Record<ContributionKind, string> = {
    health: 'BPJS Kesehatan',
    jht: 'JHT',
    jp: 'JP',
    jkk: 'JKK',
    jkm: 'JKM',
};

export const riskClasses = [
    { value: '1', label: 'Kelas 1 (0,24%)' },
    { value: '2', label: 'Kelas 2 (0,54%)' },
    { value: '3', label: 'Kelas 3 (0,89%)' },
    { value: '4', label: 'Kelas 4 (1,27%)' },
    { value: '5', label: 'Kelas 5 (1,74%)' },
];

/** Said wherever the figures are shown, so that they are not taken for more than they are. */
export const statutoryDisclaimer =
    'Dihitung dari tarif yang tersimpan di aplikasi ini. Bukan pengganti konsultan pajak, dan bukan dokumen DJP.';

/** What an employee's tax data says about each choice that is not the usual one. */
export const residencyOptions = [
    { value: 'domestic', label: 'Subjek pajak dalam negeri (PPh 21)' },
    {
        value: 'foreign',
        label: 'Subjek pajak luar negeri (PPh Pasal 26 final 20%)',
    },
];

export const unverifiedNote = 'Belum diverifikasi, periksa sebelum dipakai.';

/** Whether a kind is a percentage, so the form can say how to write the value. */
export const isRupiahKind = (kind: RateKind) =>
    kind === 'health_cap' || kind === 'jp_cap' || kind === 'ptkp' || kind === 'position_cost_cap';

/** The default code of a kind that has only one. */
export function codeHint(kind: RateKind): string {
    switch (kind) {
        case 'jkk':
            return 'Kelas risiko 1 sampai 5';
        case 'ptkp':
            return 'Status, misalnya TK/0 atau K/2';
        case 'ter':
            return 'Kategori A, B, atau C';
        default:
            return 'Isi tanda minus (-)';
    }
}

const months = new Intl.DateTimeFormat('id-ID', {
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC',
});

/** A `YYYY-MM` month, such as "November 2026". */
export const spokenMonth = (month: string) => months.format(new Date(`${month}-01T00:00:00Z`));

/** The months around the one given: a year behind and half a year ahead. */
export function monthOptions(selected: string) {
    const [year, month] = selected.split('-').map(Number);
    const found = new Set([selected]);
    for (let offset = -12; offset <= 6; offset++) {
        found.add(new Date(Date.UTC(year, month - 1 + offset, 1)).toISOString().slice(0, 7));
    }

    return [...found].sort().map((value) => ({ value, label: spokenMonth(value) }));
}
