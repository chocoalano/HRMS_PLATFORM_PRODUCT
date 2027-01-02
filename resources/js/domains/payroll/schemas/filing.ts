/**
 * What a company does with the withholding data to file with the tax office. It says what the
 * official sources say and, where they do not say, that the person must ask the tax office. Nothing
 * here is guessed: a name of a menu, a column or a date that could not be read from an official source
 * is listed in `checkWithTaxOffice`.
 */

/** When the sources below were read. */
export const SOURCES_READ_ON = '16 Desember 2026';

/** What HRMS is and is not in this, said above every part of the guide. */
export const FILING_LIMITS = [
    '{app} tidak terhubung ke DJP, tidak menyimpan nama pengguna, kata sandi, kode otorisasi, atau sertifikat DJP, dan tidak pernah menandatangani, mengunggah, melapor, atau menyetor atas nama perusahaan.',
    'Berkas dari {app} bukan bukti potong, bukan e-Bupot, dan bukan dokumen resmi DJP. Ia hanya data bantu untuk orang yang mengisi di sistem DJP.',
    'DJP memindahkan e-Bupot ke Coretax. Menurut PER-11/PJ/2025, bukti pemotongan PPh Pasal 21/26 untuk Masa Pajak sejak Januari 2025 dibuat lewat modul eBupot di Coretax dan bertanda tangan elektronik. Nama menu, templat, dan tampilan Coretax dapat berubah; yang tertulis di sini harus dicocokkan dengan layar Coretax saat Anda mengerjakannya.',
];

export type FilingStep = {
    title: string;
    text: string;
    who: 'hrms' | 'company' | 'tax-office';
};

export const filingSteps: FilingStep[] = [
    {
        who: 'hrms',
        title: 'Selesaikan tahun pajaknya di {app}',
        text: 'Kunci semua periode tahun itu, termasuk Desember atau bulan terakhir karyawan bekerja. Karyawan yang tahun pajaknya belum selesai tidak ada di berkas. Lengkapi NPWP dan NIK mereka (yang kosong ditandai di tabel), serta tandai karyawan asing dan subjek pajaknya di halaman Pajak karyawan.',
    },
    {
        who: 'company',
        title: 'Unduh berkas dan periksa sebelum dipakai',
        text: 'Periksa: NIK atau NPWP tiap karyawan sesuai kartunya, status PTKP (misalnya K/2 atau TK/0) sesuai keadaan pada 1 Januari, jumlah baris sama dengan jumlah karyawan yang Anda harapkan, dan angka bruto sama dengan jumlah gaji yang Anda bayarkan. Bandingkan angka hitungan (PKP dan PPh terutang) dengan hasil Coretax nanti: bila berbeda, yang diterbitkan sistem DJP yang berlaku, dan selisihnya ditelusuri orang pajak Anda.',
    },
    {
        who: 'company',
        title: 'Siapkan orang dan alat masuknya',
        text: 'Pemotong adalah perusahaan sebagai pemberi kerja. Yang masuk ke Coretax adalah wakil wajib pajak (atau kuasa yang ditunjuk) dengan akunnya sendiri, dan ia harus punya Kode Otorisasi DJP atau Sertifikat Elektronik untuk menandatangani (PER-11/PJ/2025, lampiran bagian "Prasyarat Penggunaan Modul eBupot"). Mengajukannya dilakukan orang itu sendiri di Coretax; {app} tidak pernah memegangnya.',
    },
    {
        who: 'company',
        title: 'Siapkan berkas impor dari templat resmi DJP',
        text: 'Unduh templat atau converter Excel ke XML untuk Bukti Pemotongan A1 (BPA1) dari halaman Template XML dan Converter Excel ke XML di pajak.go.id, jangan memakai salinan lama. Isi lembar DATA dari berkas BPA1 {app} (kolomnya sudah mengikuti urutan templat; empat kolom terakhir bukan milik templat, hapus sebelum menempel) dan dari catatan lain (lihat tabel pemetaan), lalu ekspor ke XML dengan Microsoft Excel desktop (menu Developer, Export). Periksa halaman unduhan apakah ada versi converter yang lebih baru untuk tahun pajak ini.',
    },
    {
        who: 'tax-office',
        title: 'Impor, periksa, dan terbitkan di Coretax',
        text: 'Di modul eBupot Coretax, pilih jenis bukti potong A1, lalu impor berkas XML dan periksa hasilnya (nama persis menu dan tombol: periksa ke DJP). Coretax memvalidasi NPWP, NITKU, kode objek pajak, dan tarif. Setelah benar, penandatangan menerbitkan dengan tanda tangan elektronik.',
    },
    {
        who: 'tax-office',
        title: 'Serahkan, laporkan, dan setor',
        text: 'Bukti potong A1 diberikan kepada karyawan paling lama satu bulan setelah Masa Pajak terakhir berakhir (PER-11/PJ/2025 Pasal 7). SPT Masa PPh 21/26 dilaporkan paling lama 20 hari setelah Masa Pajak berakhir dan PPh 21 disetor paling lambat tanggal 15 bulan berikutnya (PMK 81/2024 Pasal 171 dan 94, sebagaimana dibaca pada tanggal di bawah; periksa ke DJP apakah ada perubahan). Menyetor, mengisi SPT Masa, dan menandatanganinya dikerjakan manusia di Coretax.',
    },
    {
        who: 'company',
        title: 'Simpan buktinya',
        text: 'Simpan berkas XML, bukti impor, bukti potong yang terbit, dan bukti setor. Buat catatan bila ada selisih antara {app} dan Coretax, dan perbaiki sumbernya di {app} agar tahun berikutnya sama.',
    },
];

export type ColumnMap = {
    column: string;
    field: string;
    note: string;
    fills: 'direct' | 'compare' | 'none' | 'ask';
};

/**
 * The columns of the file made for the BPA1 template, in the template's order. What HRMS cannot know
 * is left empty; the last column of every row says which ones to check.
 */
export const bpa1Map: ColumnMap[] = [
    {
        column: 'Pemberi Kerja Selanjutnya',
        field: 'WorkForSecondEmployer',
        note: 'Kosong: diisi manusia bila karyawan pindah ke pemberi kerja lain.',
        fills: 'none',
    },
    {
        column: 'Masa Pajak Awal, Masa Pajak Akhir',
        field: 'TaxPeriodMonthStart, TaxPeriodMonthEnd',
        note: 'Bulan pertama dan terakhir yang kena PPh 21 di {app} pada tahun itu. Untuk disetahunkan, bulan sebagai subjek pajak dalam negeri.',
        fills: 'direct',
    },
    {
        column: 'Tahun Pajak',
        field: 'Tahun Pajak',
        note: 'Diisi langsung.',
        fills: 'direct',
    },
    {
        column: 'WNI/WNA',
        field: 'CounterpartOpt (Resident atau Foreign)',
        note: 'Dari tanda WNA di halaman Pajak karyawan. Tidak mengubah cara hitung.',
        fills: 'direct',
    },
    {
        column: 'No. Paspor',
        field: 'No. Paspor',
        note: 'Kosong: {app} tidak menyimpannya. Isi untuk WNA.',
        fills: 'none',
    },
    {
        column: 'NPWP/NIK',
        field: 'CounterpartTin',
        note: 'NIK bila ada, kalau tidak NPWP; templat menyuruh memakai NIK dan memeriksa validnya. Kosong bila keduanya kosong.',
        fills: 'direct',
    },
    {
        column: 'Status PTKP',
        field: 'Status PTKP',
        note: 'Hanya TK/0 sampai K/3. Templat juga punya HB, yang tidak didukung {app}; K/I tidak ada di templat maupun PP 58/2023.',
        fills: 'direct',
    },
    {
        column: 'Posisi',
        field: 'Posisi',
        note: 'Jabatan dari data karyawan; kosong bila belum diisi.',
        fills: 'direct',
    },
    {
        column: 'Kode Objek Pajak',
        field: 'Kode Objek Pajak',
        note: 'Selalu 21-100-01 (pegawai tetap). Periksa: pegawai tidak tetap, pensiunan, dan pegawai di daerah tertentu memakai kode lain.',
        fills: 'ask',
    },
    {
        column: 'Status Bukti Potong, Jumlah Bulan Bekerja',
        field: 'FullYear, PartialYear, Annualized',
        note: 'FullYear bila Januari sampai Desember; Annualized bila tahunnya dihitung ulang karena subjek pajak dalam negeri kurang dari 12 bulan (isi jumlah bulannya); selain itu PartialYear.',
        fills: 'direct',
    },
    {
        column: 'Gaji/Pensiun/JHT/THT',
        field: 'SalaryPensionJhtTht',
        note: 'Upah pokok dikurangi cuti tanpa upah, dijumlahkan dari periode terkunci.',
        fills: 'direct',
    },
    {
        column: 'Opsi Gross Up, Tunjangan PPh',
        field: 'Opsi Gross Up, Tunjangan PPh',
        note: 'Yes bila karyawan digross-up di {app}. Tunjangan PPh diisi 0 karena templat mengabaikannya bila Yes, dan kolom penghasilan di sini tidak memuat tunjangan itu.',
        fills: 'ask',
    },
    {
        column: 'Tunjangan Lainnya, Uang Lembur',
        field: 'Tunjangan Lainnya/Lembur',
        note: 'Lembur dan klaim yang dikenai pajak.',
        fills: 'direct',
    },
    {
        column: 'Honorarium',
        field: 'Honorarium',
        note: 'Selalu 0: {app} tidak membedakannya.',
        fills: 'none',
    },
    {
        column: 'Asuransi yang Dibayar Pemberi Kerja',
        field: 'InsurancePaidByEmployer',
        note: 'Iuran Kesehatan, JKK, dan JKM yang dibayar perusahaan (PMK 168/2023 Pasal 5 ayat 3).',
        fills: 'direct',
    },
    {
        column: 'Natura dan Kenikmatan',
        field: 'Natura',
        note: 'Manfaat pinjaman bunga rendah bila diaktifkan (nota dinas DJP ND-14/PJ/PJ.02/2024). Periksa ke konsultan pajak apakah masuk kolom ini.',
        fills: 'ask',
    },
    {
        column: 'Tantiem, Bonus, Gratifikasi, THR',
        field: 'Tantiem, Bonus, Gratifikasi, THR',
        note: 'THR dari {app}.',
        fills: 'direct',
    },
    {
        column: 'Iuran Pensiun atau Biaya THT/JHT',
        field: 'Iuran Pensiun atau Biaya THT/JHT',
        note: 'JHT dan JP bagian karyawan.',
        fills: 'direct',
    },
    {
        column: 'Zakat/Sumbangan Keagamaan',
        field: 'Zakat',
        note: 'Kosong: {app} tidak mencatat zakat. Isi bila ada.',
        fills: 'none',
    },
    {
        column: 'Nomor Bukti Potong Sebelumnya',
        field: 'Nomor Bukti Potong Sebelumnya',
        note: 'Kosong: diisi manusia bila ada.',
        fills: 'none',
    },
    {
        column: 'Fasilitas Pajak',
        field: 'N/A, DTP, ETC',
        note: 'Selalu N/A. {app} tidak menghitung fasilitas pajak.',
        fills: 'ask',
    },
    {
        column: 'PPh Pasal 21',
        field: 'Article21IncomeTax',
        note: 'Selalu 0, karena templat menulis "diisi 0". Yang dipotong {app} ada di kolom pembanding paling akhir.',
        fills: 'ask',
    },
    {
        column: 'ID TKU Pemotong, Tanggal Pemotongan',
        field: 'ID TKU Pemotong, Tanggal Pemotongan',
        note: 'Kosong: diisi manusia.',
        fills: 'none',
    },
    {
        column: '(Bukan kolom templat) Nomor karyawan, Nama, PPh 21 menurut {app}, Yang harus diperiksa',
        field: 'Tidak ada',
        note: 'Untuk mencocokkan baris dan membandingkan. Hapus sebelum menempel ke templat.',
        fills: 'none',
    },
];

/** The columns of the file of yearly figures, in order, and where each belongs on the official template. */
export const columnMap: ColumnMap[] = [
    {
        column: 'Tahun pajak',
        field: 'Tahun Pajak',
        note: 'Diisi langsung.',
        fills: 'direct',
    },
    {
        column: 'Nomor karyawan',
        field: 'Tidak ada',
        note: 'Hanya untuk mencocokkan baris dengan {app}.',
        fills: 'none',
    },
    {
        column: 'Nama',
        field: 'Tidak ada kolom nama',
        note: 'Templat tidak meminta nama; identitas diambil Coretax dari NIK atau NPWP. Pakai untuk memeriksa.',
        fills: 'none',
    },
    {
        column: 'NPWP',
        field: 'NPWP',
        note: 'Templat menyuruh mengisinya dengan NIK pegawai.',
        fills: 'direct',
    },
    {
        column: 'NIK',
        field: 'NPWP',
        note: 'NIK harus valid; Coretax memeriksanya. Pencocokan NIK dengan NPWP dilakukan DJP.',
        fills: 'direct',
    },
    {
        column: 'Status PTKP',
        field: 'Status PTKP',
        note: 'Format seperti K/2 atau TK/0.',
        fills: 'direct',
    },
    {
        column: 'Penghasilan bruto setahun',
        field: 'Gaji, Tunjangan PPh, Tunjangan Lainnya/Lembur, Honorarium, Asuransi, Natura, Tantiem/Bonus/THR',
        note: 'Templat meminta tujuh komponen, bukan satu angka. Berkas ini hanya memuat jumlahnya; rinciannya ada di berkas BPA1.',
        fills: 'ask',
    },
    {
        column: 'Biaya jabatan',
        field: 'Bukan isian (dihitung Coretax)',
        note: 'Pembanding terhadap hasil Coretax.',
        fills: 'compare',
    },
    {
        column: 'Iuran pensiun dan hari tua',
        field: 'Iuran Pensiun atau Biaya THT/JHT',
        note: 'Diisi langsung.',
        fills: 'direct',
    },
    {
        column: 'Penghasilan neto',
        field: 'Bukan isian (dihitung Coretax)',
        note: 'Pembanding.',
        fills: 'compare',
    },
    {
        column: 'PTKP',
        field: 'Bukan isian (dari Status PTKP)',
        note: 'Pembanding. {app} memakai tarif tersimpan; periksa nilai PTKP yang berlaku ke DJP.',
        fills: 'compare',
    },
    {
        column: 'Penghasilan kena pajak',
        field: 'Bukan isian (dihitung Coretax)',
        note: 'Pembanding.',
        fills: 'compare',
    },
    {
        column: 'PPh 21 terutang setahun',
        field: 'Bukan isian (dihitung Coretax)',
        note: 'Pembanding.',
        fills: 'compare',
    },
    {
        column: 'PPh 21 dipotong setahun',
        field: 'PPh Pasal 21 (di templat)',
        note: 'Templat menulis "diisi 0" di kolom ini sementara petunjuknya menyebut total yang telah dipotong. Artinya tidak dapat dipastikan dari sumber resmi: periksa ke DJP sebelum mengisinya.',
        fills: 'ask',
    },
    {
        column: 'Catatan',
        field: 'Tidak ada',
        note: 'Pengingat bahwa berkas ini bukan dokumen DJP.',
        fills: 'none',
    },
];

/** What the template asks that the BPA1 file leaves empty or fills only as a starting point, and so a person fills in. */
export const notInTheFile: string[] = [
    'NPWP pemotong (harus sama dengan NPWP yang dipakai masuk, sel A1 templat) dan ID TKU atau NITKU pemotong',
    'Tanggal Pemotongan (tidak boleh lebih awal dari masa pajak)',
    'Nomor paspor karyawan asing, Pemberi Kerja Selanjutnya, dan Nomor Bukti Potong Sebelumnya bila ada penggabungan',
    'Zakat atau sumbangan keagamaan wajib yang dibayarkan lewat pemberi kerja ({app} tidak mencatatnya)',
    'Kode Objek Pajak yang benar ({app} mengisi 21-100-01, untuk pegawai tetap)',
    'Fasilitas Pajak ({app} mengisi N/A) dan isi kolom PPh Pasal 21 sesuai petunjuk DJP ({app} mengisi 0)',
    'Karyawan yang dikenai PPh Pasal 26 tidak ada di berkas: bukti potongnya bukan BPA1 (templat BP26)',
    'Status PTKP K/I dan HB tidak didukung {app}',
];

/** What stays with a person at the tax office and the company. HRMS does none of it. */
export const stillHumans: string[] = [
    'Masuk ke Coretax dengan akun sendiri dan, untuk badan, bertindak sebagai wakil atau kuasa wajib pajak',
    'Memilih kode objek pajak, masa pajak, dan fasilitas yang berlaku',
    'Mengimpor, memeriksa hasil, memperbaiki yang ditolak, dan menandatangani dengan tanda tangan elektronik',
    'Memastikan NIK atau NPWP tiap karyawan valid di DJP',
    'Mengisi dan menyampaikan SPT Masa PPh 21/26, lalu membayar dengan kode billing yang diterbitkan sistem',
    'Memberikan bukti potong kepada karyawan dan menyimpannya',
];

/** What could not be settled from an official source, so it is not said as if it were. */
export const checkWithTaxOffice: string[] = [
    'Tanggal penghentian aplikasi e-Bupot 21/26 yang lama (PER-11/PJ/2025 hanya mengatur peralihan untuk Masa Pajak sampai Desember 2024)',
    'Nama persis menu dan tombol di Coretax (impor, pemantauan hasil impor, terbitkan, billing)',
    'Batas jumlah baris atau ukuran berkas per impor',
    'Apakah ada versi converter BPA1 yang lebih baru dari yang tercatat di halaman DJP (7 November 2024) untuk tahun pajak ini',
    'Arti kolom "PPh Pasal 21" pada templat BPA1 yang bertuliskan "diisi 0"',
    'Apakah tambahan 20% PPh 21 bagi yang tanpa NPWP/NIK (UU PPh Pasal 21 ayat 5a) berlaku pada tarif efektif bulanan dan bagaimana hubungannya dengan NIK yang valid di sistem DJP',
    'Apakah manfaat pinjaman bunga rendah (nota dinas ND-14/PJ/PJ.02/2024, bukan peraturan) masuk kolom Natura di BPA1',
    'Apakah gross-up pada masa pajak terakhir disetahunkan dengan cara yang sama (tidak ada contoh resmi)',
    'Bukti potong dan tarif PPh Pasal 26 menurut perjanjian penghindaran pajak berganda (P3B), dan pengkreditan PPh 26 saat menjadi subjek pajak dalam negeri (PMK 168/2023 Pasal 14 ayat 3)',
    'Perubahan PTKP, tarif efektif bulanan, dan insentif PPh 21 ditanggung pemerintah untuk tahun pajak ini',
    'Peraturan yang mengubah PER-11/PJ/2025 dan PMK 81/2024 (misalnya PER-12/PJ/2026): tanggal berlaku dan isinya tidak terbaca dari teks resmi',
    'Cara masuk dan penunjukan penandatangan untuk badan di tampilan Coretax saat ini',
];

/** The two files, each with the table that says where its columns go. */
export const columnMaps = [
    {
        id: 'bpa1',
        title: 'Berkas BPA1 (urutan kolom templat DJP)',
        items: bpa1Map,
    },
    {
        id: 'a1',
        title: 'Berkas angka setahun (kolom seperti Formulir 1721-A1)',
        items: columnMap,
    },
] as const;

export type Source = {
    label: string;
    address: string;
    kind: 'resmi' | 'sekunder';
};

export const sources: Source[] = [
    {
        label: 'PER-11/PJ/2025 tentang Ketentuan Pelaporan PPh, PPN, PPnBM, dan Bea Meterai dalam rangka Pelaksanaan Sistem Inti Administrasi Perpajakan (ditetapkan 22 Mei 2025). Dibaca dari salinan berkas yang beredar; salinan di pajak.go.id sedang tidak dapat dibuka.',
        address: 'https://jdih.kemenkeu.go.id/dok/per-11pj2025/files',
        kind: 'resmi',
    },
    {
        label: 'PMK 81 Tahun 2024 tentang Ketentuan Perpajakan dalam Rangka Pelaksanaan Sistem Inti Administrasi Perpajakan (Pasal 94, 171). Telah diubah beberapa kali; perubahannya tidak diperiksa.',
        address: 'https://peraturan.bpk.go.id/Details/306614/pmk-no-81-tahun-2024',
        kind: 'resmi',
    },
    {
        label: 'Halaman DJP: Template XML dan Converter Excel ke XML (BPA1, BPA2, BPMP, BP21, BP26)',
        address: 'https://www.pajak.go.id/en/get-to-know-coretax/annual-tax-return/xml-template',
        kind: 'resmi',
    },
    {
        label: 'Panduan DJP: Panduan Menggunakan File Converter Excel to XML Coretax',
        address: 'https://www.pajak.go.id/media/user-manual-convert-excel-to-xml-bf160050',
        kind: 'resmi',
    },
    {
        label: 'Halaman DJP Coretaxpedia: Bagaimana mendapat kode otorisasi (diperbarui 30 September 2025)',
        address: 'https://pajak.go.id/coretaxpedia/bagaimana-mendapat-kode-otorisasi',
        kind: 'resmi',
    },
    {
        label: 'Pengumuman DJP 10 Maret 2026: Imbauan penerbitan bukti potong dalam rangka pelaporan SPT Tahunan melalui Coretax DJP',
        address:
            'https://pajak.go.id/id/pengumuman/imbauan-penerbitan-bukti-potong-pajak-penghasilan-dalam-rangka-pelaporan-spt-tahunan',
        kind: 'resmi',
    },
    {
        label: 'PMK 168 Tahun 2023 tentang Pelaksanaan Pemotongan PPh Pasal 21 (biaya jabatan, tarif efektif, penghitungan masa pajak terakhir)',
        address: 'https://peraturan.go.id/files/permenkeu-no-168-tahun-2023.pdf',
        kind: 'resmi',
    },
    {
        label: 'DDTCNews, 12 April 2026: Kapan batas waktu bayar dan lapor SPT Masa PPh 21 (mengutip Kring Pajak; hanya petunjuk)',
        address:
            'https://news.ddtc.co.id/berita/nasional/1818651/kapan-batas-waktu-bayar-dan-lapor-spt-masa-pph-21-begini-aturannya',
        kind: 'sekunder',
    },
];

/** Where to ask. */
export const TAX_OFFICE_HELP = 'Kring Pajak 1500200, atau situs resmi www.pajak.go.id.';
