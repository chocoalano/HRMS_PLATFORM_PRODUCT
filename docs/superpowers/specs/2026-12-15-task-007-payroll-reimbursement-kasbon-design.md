# Task 007: reimbursement, kasbon, dan jembatan payroll

**Tanggal:** 2026-12-15. **Status:** dikerjakan atas perintah "lanjut kerjakan Task 007". Semua keputusan produk di bawah diambil sebagai product owner sementara (preferensi pengguna: putuskan lalu terapkan, jangan tanya satu per satu) dan boleh diubah. Pola umum Talenta (klaim bertanggal dan berplafon, pinjaman yang dipotong lewat payroll, payroll yang dikunci setelah dipratinjau) dijadikan arah; pusat bantuannya menolak pembacaan otomatis, jadi tidak ada kutipan halaman yang dibaca penuh.

## 1. Maksud

HRMS memegang variabel HR (hari kerja, cuti tanpa upah, lembur, klaim, cicilan), bukan mesin pajak. Tujuannya: periode payroll tidak lagi disusun dari gabungan Excel; setiap angka dapat ditelusuri ke sumbernya; setelah dikunci, tidak ada angka yang berubah diam-diam; Finance menerima ekspor yang tidak ganda dan bisa direkonsiliasi.

**Bukan tujuan:** PPh 21, BPJS, THR, bunga pinjaman, pembayaran bank, tanda tangan slip, dokumen pajak (bukti potong), EWA, OCR struk. **Anti-tujuan:** angka di snapshot yang terkunci berubah karena data hulu berubah; kasbon yang memotong gaji sampai nol; struk yang sama dibayar dua kali.

## 2. Urutan: tiga fase, tiap fase utuh dan teruji

1. **Reimbursement** (`reimbursement`): kategori, klaim, plafon, struk, persetujuan, status bayar.
2. **Kasbon** (`cash_advance`): kebijakan, pengajuan, pencairan, jadwal cicilan, pelunasan.
3. **Jembatan payroll** (`payroll`): periode dengan state machine, snapshot berlapis sumber, kunci empat-mata, ekspor idempoten, pengakuan, rekonsiliasi, buka kembali, rincian untuk karyawan, laporan.

Arah dependensi: `payroll` memakai `reimbursement` dan `cash_advance` lewat akarnya; keduanya memakai `approvals` dan `organization`, dan tidak mengenal `payroll`.

## 3. Keputusan

### Reimbursement

| # | Keputusan | Alasan |
|---|---|---|
| R1 | Kategori dibuat HR (nama, plafon per klaim, per bulan, per tahun, semuanya boleh kosong; wajib struk; kena pajak atau tidak; masa kerja minimal dalam bulan). Tanpa kategori bawaan | Kebijakan tiap perusahaan berbeda; tebakan bawaan berbahaya |
| R2 | Klaim: kategori, tanggal pengeluaran (tidak di masa depan, paling lama 60 hari lalu), jumlah rupiah utuh, keterangan, struk (opsional atau wajib menurut kategori; PDF atau gambar, paling besar 5 MB, disimpan terenkripsi di brankas berkas) | Mengikuti pola lampiran cuti |
| R3 | Plafon dihitung dari klaim yang menunggu, disetujui, dan dibayar pada bulan atau tahun tanggal pengeluaran; klaim menunggu ikut memesan plafon, seperti saldo cuti. Melebihi plafon ditolak saat mengajukan | Satu aturan dengan cuti |
| R4 | Dobel: struk dengan sidik SHA-256 yang sama dengan klaim aktif siapa pun ditolak; karyawan, kategori, tanggal, dan jumlah yang sama dengan klaim aktif ditolak | Tidak ada pembayaran ganda |
| R5 | Persetujuan lewat mesin persetujuan (`Subject::Reimbursement`), aturan bawaan 1 lapis, boleh ditambah giliran Finance. Izin kelola: `reimbursement.manage` (HR Officer, HR Manager). Disetujui atau ditolak utuh; tidak ada persetujuan sebagian | Sederhana; sebagian dapat menyusul |
| R6 | Status: menunggu, disetujui, ditolak, dibatalkan, dibayar. Setelah disetujui, jalannya ke "dibayar" ada dua: masuk snapshot periode lalu dibayar saat periode diakui (default), atau Finance menandai dibayar langsung dengan nomor referensi (di luar payroll) | Menutup kedua cara perusahaan membayar |
| R7 | Perlakuan pajak hanya dicatat (bendera kena pajak per kategori, ikut ke snapshot); tidak dihitung | HRMS bukan mesin pajak |

### Kasbon

| # | Keputusan | Alasan |
|---|---|---|
| K1 | Kebijakan per tenant: batas jumlah sebagai kelipatan gaji (pokok + tunjangan tetap) bulan ini, bawaan 3; tenor paling lama dalam bulan, bawaan 12; kasbon terbuka paling banyak per karyawan, bawaan 1; sejak 2026-12-18 batas jumlah bersifat akumulasi ([keputusan](2026-12-18-keputusan-perburuan-bug.md) no. 1); masa kerja minimal, bawaan 3 bulan; potongan paling banyak persen dari upah periode, bawaan 50 (PP 36/2021 pasal 65) | Batas ada di data, bukan di kode |
| K2 | Tanpa bunga. Cicilan sama rata, sisa pembulatan di cicilan terakhir | Sederhana dan jelas bagi karyawan |
| K3 | Alur: ajukan, disetujui lewat mesin persetujuan (`Subject::CashAdvance`, izin `cash_advance.manage`), dicairkan oleh Finance (tanggal dan referensi), lalu jadwal dibuat mulai periode bulan berikutnya | Jadwal baru pasti setelah uang keluar |
| K4 | Cicilan: terjadwal, dipotong (saat periode diakui), gagal, dibebaskan, dilunasi. Tidak cukup upah (di atas batas persen K1) membuat cicilan itu gagal utuh dan membuka pengecualian rekonsiliasi; Finance memutuskan: geser ke akhir jadwal, atau bebaskan dengan alasan | Mengikuti README: potongan gagal jadi pengecualian |
| K5 | Pelunasan dipercepat oleh Finance mencatat jumlah sisa dan menutup cicilan yang tersisa | Kebutuhan nyata |
| K6 | Karyawan berhenti dengan sisa kasbon ditandai di daftar kesiapan periode sebagai peringatan, bukan penghalang | Penyelesaiannya di luar sistem |

### Jembatan payroll

| # | Keputusan | Alasan |
|---|---|---|
| P1 | State periode: `preview`, `locked`, `exported`, `acknowledged`; "open" adalah periode yang belum punya baris. Buka kembali membawa periode kembali ke `preview` dengan versi naik satu | README |
| P2 | Pratinjau menyusun snapshot draf: tiap karyawan punya baris komponen bertanda (pokok prorata, potongan cuti tanpa upah, lembur, reimbursement, potongan kasbon) dengan jenis sumber, id sumber, dan versi aturan. Menyusun ulang menimpa draf, tidak pernah snapshot terkunci | Jejak sumber untuk tiap angka |
| P3 | Kunci butuh izin `payroll.lock`, orang berbeda dari penyusun pratinjau terakhir (empat mata), dan daftar kesiapan tanpa penghalang. Penghalang: cuti atau lembur menunggu di periode, lembur disetujui tanpa absen pulang, karyawan aktif tanpa gaji, berhenti tanpa tanggal, periode sebelumnya masih draf. Peringatan (tidak menghalangi): kasbon karyawan yang berhenti, klaim menunggu | Pemisahan tugas |
| P4 | Saat kunci, snapshot menjadi tetap: baris tidak pernah diubah atau dihapus; klaim dan cicilan yang dicakup ditandai dengan id periode dan tidak masuk periode lain | Tidak ada perubahan diam-diam |
| P5 | Ekspor ke Finance: dokumen berversi `hrms.payroll.cutoff.v1` (JSON dan CSV), kunci idempoten `<tenant>:<periode>:v<versi>`, sidik SHA-256 isinya. Membuat ekspor dua kali untuk versi yang sama memberi ekspor yang sama. Peristiwa `cutoff_exported.v1` lewat outbox, yang sudah punya coba ulang dan antrean gagal | Memakai mesin yang ada |
| P6 | Pengakuan oleh Finance mencatat referensi penyedia dan total yang diterima. Selisih dari snapshot tidak mengakui periode, dan membuka pengecualian `export_mismatch`. Pengakuan dengan referensi yang sama diulang tidak menulis ulang | Rekonsiliasi, bukan ekspor ulang buta |
| P7 | Saat diakui: klaim di periode itu menjadi dibayar, cicilan menjadi dipotong | Kapan uang dianggap keluar |
| P8 | Buka kembali butuh izin `payroll.reopen`, alasan wajib, dan boleh dari `locked`, `exported`, atau `acknowledged`. Snapshot lama disimpan sebagai versi digantikan; tanda periode di klaim dan cicilan dilepas; audit dan peristiwa `cutoff_reopened.v1` | Pengecualian terkontrol |
| P9 | Karyawan melihat rincian miliknya sendiri (komponen per periode) setelah periode `exported`. Itu bukan slip gaji karena tanpa pajak dan BPJS, dan halaman menyebutnya. Setiap pembukaan tercatat | Kejujuran produk; akses sensitif diaudit |
| P10 | Laporan: kesiapan periode, pekerjaan ulang (jumlah buka kembali), ringkasan komponen per periode (lembur, cuti tanpa upah), umur reimbursement disetujui yang belum dibayar, plafon terpakai, kasbon terutang | Daftar README yang bisa dihitung dari data kita; EWA dan selisih akuntansi menyusul |

### Izin baru

| Izin | Untuk | Peran bawaan |
|---|---|---|
| `reimbursement.manage` | Kategori, memutuskan klaim siapa pun, menandai dibayar | HR Officer, HR Manager |
| `cash_advance.manage` | Kebijakan, memutuskan kasbon siapa pun, mencairkan, melunasi, menyelesaikan pengecualian | HR Manager |
| `payroll.lock` | Mengunci periode | tidak ada di peran bawaan; diberikan eksplisit (empat mata) |
| `payroll.reopen` | Membuka kembali periode | tidak ada di peran bawaan |

Mengajukan memakai `self.view`. Migrasi tenant memberi izin baru ke peran bawaan yang sudah ada, seperti migrasi sebelumnya.

## 4. Pendekatan yang dipertimbangkan

- **A. Periode dihitung ulang tiap dibuka (seperti simulasi sekarang).** Murah, tetapi tidak ada angka tetap dan tidak ada jejak; menolak tujuan.
- **B. Snapshot baris-komponen berlapis sumber (dipilih).** Satu tabel baris bertanda dengan sumber; mudah ditelusuri, dibandingkan antarversi, dan diekspor.
- **C. Satu dokumen JSON per periode.** Mudah ditulis, tetapi laporan dan rincian karyawan harus membongkar dokumen, dan sulit dijaga tidak berubah.

Pembacaan sumber (hari kerja, lembur, cuti) tetap lewat akar `attendance`, `leave`, `overtime`; penghitungan prorata memakai `compute` yang ada.

## 5. Yang diserahkan ke pembangun

Nama kolom, bentuk halaman, dan teks pesan; urutan mengerjakan di dalam fase; dan semua yang tidak disebut di atas, selama §1 dan aturan arsitektur terpenuhi.

## 6. Yang tidak dikerjakan sekarang

EWA (butuh penyedia berizin dan persetujuan hukum; belum ada penyedia), dokumen pajak, OCR struk, akses API bearer untuk pengakuan (pengakuan lewat halaman dulu), selisih akuntansi, persetujuan klaim sebagian, bunga kasbon.
