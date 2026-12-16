# Task 007 — Payroll Bridge, Reimbursement, dan Kasbon

**Status:** `RUNTIME` (Fase 1-7 dan 9-11 selesai di sisi server, web, dan aplikasi mobile ESS; lihat "Belum ada" untuk yang belum)  
**Fase:** P3  
**Owner:** Finance + Payroll  
**Dependensi:** 004, 005, 006

## Yang sudah ada di runtime (2026-12-16)

Keputusan produk: [rancangan Task 007](../../superpowers/specs/2026-12-15-task-007-payroll-reimbursement-kasbon-design.md) dan [rencana](../../superpowers/plans/2026-12-15-task-007-payroll-reimbursement-kasbon.md).

- **Simulasi payroll:** gaji per karyawan berlaku mulai tanggal tertentu, prorata, potongan cuti tanpa upah, upah lembur, unduh CSV.
- **Reimbursement** (`reimbursement`): kategori dan plafon, klaim dengan struk, persetujuan, ditandai dibayar, laporan umur.
- **Klaim sebagian** (Fase 4, keputusan S1-S2): penyetuju boleh menyetujui jumlah yang lebih kecil dari ajuan (lebih dari nol, tidak melebihi ajuan) dengan alasan wajib. Klaim menyimpan `amount` (diajukan) dan `approved_amount` (diputuskan) beserta alasannya. Plafon bulan dan tahun, snapshot payroll, laporan, audit (`reimbursement.amount_adjusted`, `reimbursement.approved`), peristiwa bayar (`amount` = yang dibayar, ditambah `requested_amount` dan `approved_amount`), dan tampilan karyawan memakai jumlah yang benar; klaim lama dianggap disetujui sebesar `amount`. Giliran berikutnya mempertahankan jumlah giliran sebelumnya dan hanya bisa menaikkannya dalam plafon.
- **Kasbon** (`cash_advance`): aturan, pengajuan, persetujuan, pencairan, jadwal cicilan, pelunasan awal, geser atau bebaskan cicilan gagal.
- **Bunga kasbon** (Fase 4, keputusan S3-S6): bunga flat per tahun dalam basis poin di aturan (`interest_bps_per_year`, bawaan 0; batas `max_interest_bps`, bawaan 2.400 dan paling tinggi 10.000). Total bunga = pokok x bunga x tenor / 12, dibulatkan ke rupiah, dibagi rata ke cicilan dengan sisa di cicilan terakhir; cicilan = bagian pokok + bagian bunga. Bunga dikunci saat pencairan; batas potongan dari gaji periode (K1) memakai cicilan penuh. Pelunasan dipercepat membayar sisa pokok ditambah bunga cicilan yang sudah jatuh tempo, bunga cicilan mendatang dibebaskan dan dicatat. Halaman aturan memberi peringatan pajak (pinjaman berbunga rendah dapat menjadi tunjangan kena pajak; tidak dihitung otomatis). Kasbon lama berbunga 0.
- **Integrasi Finance** (Fase 5, keputusan F1-F5; domain `integrations`): (1) *Pengakuan lewat API* `POST /api/v1/hrms/payroll/exports/{key}/acknowledgement` dengan token SSO dan izin `payroll.manage`, aturan sama dengan halaman. (2) *Titik akuntansi* per tenant (halaman Titik akuntansi, izin `integrations.manage` yang tidak ada di peran bawaan): alamat https, rahasia penandatangan terenkripsi yang tidak tampil lagi, aktif atau mati, uji sambungan. (3) *Pengiriman* peristiwa `hrms.payroll.cutoff_exported.v1` bertanda tangan HMAC-SHA256 ke titik aktif, tenggat 10 detik, tanpa redirect, jeda ulang 1, 5, 30, 120, 720 menit (paling banyak 6 percobaan), lalu antrean gagal, pengecualian `delivery_failed`, dan kirim ulang manual dengan isi dan kunci yang sama. (4) *Diterima bukan diakui:* balasan 2xx hanya berarti penerima menerima; status pengiriman tampil terpisah dari pengakuan. (5) *Selisih akuntansi:* halaman dan CSV per periode (total snapshot, total diakui, selisih, umur pengecualian terbuka, status pengiriman).
- **Kepatuhan penggajian** (Fase 6, keputusan T1-T9; domain `statutory`): BPJS Kesehatan, JHT, JP, JKK, dan JKM; PPh 21 bulanan metode TER dan penghitungan tahunan di Desember atau bulan terakhir bekerja; THR menurut acara hari raya; semuanya dari tarif berlaku-mulai yang disimpan beserta peraturan sumbernya dan tanda sudah atau belum diverifikasi. Mati bawaan per tenant; bila dinyalakan, pratinjau baru memakai kontrak ekspor `hrms.payroll.cutoff.v2` dan periode lama tetap v1. Baris tarif yang dipakai disimpan di snapshot, jadi periode terkunci tidak berubah walau tarif diganti. Slip gaji resmi (pendapatan, potongan, dibayar pemberi kerja) untuk periode yang dihitung dengan aturan ini, dengan tombol cetak atau simpan PDF lewat dialog cetak peramban; periode lama tetap rincian. Data bukti potong tahunan per karyawan (CSV, kolom Formulir 1721-A1). Izin `statutory.manage` (HR Manager). **Batas jujur:** hasilnya perhitungan dari tarif yang tersimpan, bukan pengganti konsultan pajak; data bukti potong bukan bukti potong, bukan e-Bupot, dan bukan dokumen DJP; pembulatan TER bulanan ke bawah belum dipastikan dari peraturan; status K/I, insentif PPh 21 DTP, dan penyaringan THR menurut agama tidak dikerjakan; karyawan asing, gross-up, dan tarif 20% tanpa NPWP dikerjakan di Fase 10 (di bawah). Sumber dan angkanya ada di bagian "Fase 6" [rancangan Fase 4-7](../../superpowers/specs/2026-12-15-task-007-fase-4-7-design.md).
- **Penarikan upah lebih awal / EWA** (Fase 7, keputusan E1-E7; domain `earned_wage`). *HRMS bukan penyedia EWA dan tidak memegang dana*: pencairan dilakukan penyedia milik perusahaan; HRMS menghitung batas, memanggil penyedia lewat kontrak `http_v1`, mencatat, dan memotongnya dari gaji. Mati bawaan per tenant; dinyalakan pemegang `earned_wage.manage` (tidak ada di peran bawaan manapun, tanpa migrasi pemberian izin) dengan pernyataan perusahaan memegang izin dan perjanjian penyedia, dicatat di audit beserta versinya. Aturan: batas persen upah terakumulasi (bawaan 50), minimum, maksimum, penarikan per periode, masa kerja minimal, biaya (tetap atau persen, ditanggung karyawan atau perusahaan). Karyawan menyetujui syarat berversi sebelum menarik; syarat yang berubah meminta persetujuan ulang. Batas penarikan = upah terakumulasi x persen dikurangi penarikan yang belum dipotong, cicilan kasbon, dan perkiraan BPJS dan PPh 21, dan tidak membuat bersih periode negatif. Penarikan melewati port `EarnedWageProvider` (adapter `sandbox` bawaan dan `http_v1`) dengan kunci idempoten; hasilnya `paid`, `failed`, atau `unknown`, dan `unknown` ditanyakan ke penyedia (otomatis tiap lima menit atau tombol) sebelum dikirim ulang. Dua permintaan serentak diserialkan per karyawan. Pelunasan: baris `ewa` negatif di snapshot payroll dari batas potongan K1 yang sama dengan kasbon (sesudah BPJS dan PPh 21), kontrak ekspor `hrms.payroll.cutoff.v3` hanya untuk periode yang memuat baris `ewa`; potongan yang kurang menjadi pengecualian `ewa_deduction_failed` (geser atau bebaskan dengan alasan); membuka kembali periode melepas ikatannya. Halaman web: Tarik upah (karyawan), Aturan penarikan upah, Antrean penarikan upah, dan Eksposur penarikan upah dengan CSV (sel lewat `safe_cell`).
- **Pembaca struk / OCR** (Fase 7, keputusan E8-E9; di `integrations` dan `reimbursement`). Mati bawaan per tenant; dinyalakan pemegang `integrations.manage` dengan pernyataan bahwa berkas struk boleh dikirim ke penyedia (halaman Pembaca struk). Di formulir klaim, **Baca struk** mengirim berkas ke penyedia (`sandbox` atau `http_v1`) dan menampilkan **usulan** toko, tanggal, total, dan keyakinan; karyawan menekan Pakai usulan untuk mengisi jumlah dan tanggal, tidak pernah otomatis. Hasil disimpan sebagai metadata struk (per karyawan dan SHA-256 berkas) dan ditautkan ke klaim dari berkas yang diunggah. Bila total terbaca berbeda lebih dari 1% dari jumlah klaim, penyetuju melihat **peringatan** di Kotak persetujuan; klaim tidak ditahan. Tiap pengiriman berkas dicatat di audit (`integrations.receipt_sent`: penyedia, host, SHA-256, byte; tanpa isi). Pembaca yang gagal atau mati tidak menghalangi klaim. Batas berkas tetap 5 MB, pdf, jpg, png.
- **Fase 9 (2026-12-16): sisa batas Fase 8.** (1) *Lonceng:* penarikan upah yang `failed` atau `unknown` membunyikan lonceng pemegang `earned_wage.manage` (tautan ke Antrean penarikan upah); karyawan yang menarik mendapat lonceng untuk miliknya yang dibayarkan atau tidak dibayarkan (tautan ke rincian). Satu lonceng per penarikan dan keadaan walau rekonsiliasi berulang; isinya hanya nama dan jumlah, tanpa referensi atau pesan galat penyedia; lonceng antrean selesai sendiri bila penarikan menjadi dibayarkan, dicatat hasilnya, atau ditutup. (2) *Laporan payroll per periode* punya kolom **Penarikan upah** (jumlah yang dipotong per karyawan dan total periode, dari snapshot) dan tombol **Unduh CSV** (`/payroll/reports/export`, sel lewat `safe_cell`, 12 periode terakhir). (3) *Rute bearer* (token SSO, throttle sama dengan rute bearer lain, hanya milik sendiri) dan OpenAPI: lihat "Rute bearer penarikan upah" di bawah. (4) *Aplikasi mobile ESS:* layar **Tarik upah** (Akun > Layanan) dan lapisan data **Baca struk**; lihat `ess_mobile/README.md`. (5) *Panduan DJP* di halaman **Data bukti potong** dan di README ini ("Dari data bukti potong ke e-Bupot dan Coretax"). (6) *Perbaikan:* versi syarat EWA naik juga saat batas minimum, maksimum, jumlah per periode, atau masa kerja berubah; galat keputusan di Kotak persetujuan tampil di bawah barisnya; keterangan dari server memakai tanggal dan bulan Indonesia ("10 Desember 2026"); penarikan `failed` berlabel **Tidak dibayarkan** dan **Tidak dipotong** (bukan "Ditolak penyedia" atau "Dipotong dari gaji"), karena `failed` juga bisa berarti penyedia tidak pernah menerimanya.
- **Fase 10 (2026-12-16): sisa batas pajak dan serah akuntansi.** Sumber dibaca 2026-12-16; keputusan, sumber, dan penyimpangan lengkap di bagian "Fase 10" [rancangan Fase 4-7](../../superpowers/specs/2026-12-15-task-007-fase-4-7-design.md). Satu migrasi tenant (`2026_12_16_120000_add_tax_subject_to_statutory_profiles`); tidak ada izin baru dan tidak ada rute API baru. Semua mati atau kosong bawaan, periode terkunci tidak berubah, dan komponen baru hanya muncul di pratinjau baru dengan kontrak ekspor `hrms.payroll.cutoff.v4` (v3 ditambah `tax_allowance`, `pph21_surcharge`, `pph26`, `loan_benefit`). (1) *Status K/I ditolak* dengan alasan (PP 58/2023 Pasal 2 ayat 4 tidak mengenalnya, templat BPA1 juga tidak; HB juga tidak didukung). (2) *Tambahan 20% bagi yang tanpa NPWP maupun NIK* (UU PPh Pasal 21 ayat 5a) sebagai baris tarif `no_tax_id_surcharge` yang **belum diverifikasi**, dihitung sebagai baris tersendiri; tidak berlaku bila ada NIK. (3) *Karyawan asing:* penanda WNA, subjek pajak dalam negeri atau luar negeri, tanggal mulai dan berakhir; luar negeri dikenai PPh Pasal 26 final 20% (`art26`); yang menjadi atau berhenti menjadi subjek pajak dalam negeri di tengah tahun disetahunkan (contoh resmi Tuan C dan E lulus sebagai uji tabel). (4) *Gross-up PPh 21* per karyawan (hanya bersama "pajak ditanggung"): baris "Tunjangan PPh 21" sebesar pajaknya, masuk bruto, dasar BPJS tetap, gaji bersih tetap (contoh resmi Tuan G lulus). (5) *Pinjaman bunga rendah:* manfaat = biaya dana perusahaan (baris tarif `loan_cost_of_fund`, **tanpa nilai bawaan, jadi mati**) dikurangi bunga yang dibayar, dipajaki sebagai penghasilan; dasarnya nota dinas DJP ND-14/PJ/PJ.02/2024 (bukan peraturan). (6) *Periode lama yang belum pernah dikirim ke sistem akuntansi:* tidak dikirim otomatis; kartu "Belum pernah dikirim" di **Selisih akuntansi** dan tombol Kirim (`payroll.manage`, audit `payroll.deliveries_queued`, idempoten, titik mati atau tidak ada: tidak mengirim dan alasannya tampil). (7) *Data untuk templat BPA1:* berkas baru `/payroll/withholding/bpa1` berurutan seperti lembar DATA templat DJP 7 November 2024; panduan dan pemetaan di bawah diperbarui.
- **Fase 11 (2026-12-16): zona waktu per tenant.** Sebelumnya seluruh aplikasi menurunkan "hari ini" dari UTC, sehingga antara 00:00 dan 07:00 WIB tanggal klaim, tanggal usulan OCR, `requested_on` penarikan upah (penentu periode payroll), dan bulan payroll bawaan jatuh ke hari sebelumnya. Kini ada pengaturan **Administrasi > Zona waktu** (`/organization/time-zone`, izin `permissions.manage` tingkat perusahaan, tidak ada izin baru): satu nama IANA per tenant (`hrms.tenant_settings`, migrasi `2026_12_16_130000_create_tenant_settings`), **bawaan `Asia/Jakarta`**, hanya nama tempat yang dikenal (`Mars/Olympus`, `UTC`, `Etc/*` ditolak dengan "Zona waktu ini tidak dikenal. Pilih dari daftar."). Semua tanggal bisnis lewat satu pintu di `src/shared/tenancy/zone.rs` (`tenancy::today()`, `date_of`, `stamp`), yang dibaca `tenancy::run` sekali per pekerjaan; jam yang disimpan tetap UTC dan hanya tampilannya yang dikonversi (satu pembantu `resources/js/shared/lib/format.ts`, zona dikirim lewat prop bersama `auth.time_zone`). **Data lama tidak berubah**: hanya tanggal yang ditentukan sesudah perubahan mengikuti zona baru, termasuk periode yang sedang berjalan; halaman memperingatkannya. Bila ada periode payroll terkunci atau diserahkan yang belum diakui Finance, mengubah zona meminta pernyataan "Saya mengerti" (server menolak tanpanya) dan jumlahnya dicatat di audit `organization.time_zone_changed` (`from`, `to`, `fixed_periods`). Absensi tetap memakai zona tiap lokasi; zona tenant hanya cadangan tanpa lokasi (+8 menjadi WITA, +9 menjadi WIT, selain itu WIB). Dengan sengaja tetap UTC: ambang retensi, kunci idempoten, cap tanda tangan pengiriman, sidik dan kontrak ekspor. `/api/v1/hrms/context` memuat `tenant.time_zone` (opsional, OpenAPI diperbarui); waktu API tetap ISO 8601. Audit lengkap tempat (kelas a/b/c/d), keputusan, bukti, dan batas ada di bagian "Fase 11" [rancangan Fase 4-7](../../superpowers/specs/2026-12-15-task-007-fase-4-7-design.md).
- **Jembatan payroll** (`payroll`): periode sebagai state machine `open → preview → locked → exported → acknowledged`; snapshot berversi dengan garis per karyawan (upah, cuti tanpa upah, lembur, reimbursement, cicilan kasbon); daftar kesiapan (penghalang dan peringatan); kunci oleh orang kedua; serah ke Finance idempoten (CSV dan JSON, kontrak `hrms.payroll.cutoff.v1`, sidik SHA-256); pengakuan Finance dengan referensi dan total, selisih menjadi pengecualian; buka kembali dengan alasan dan versi baru (membalik pembayaran klaim dan potongan cicilan); pengecualian cicilan gagal; halaman Laporan payroll; Rincian gaji karyawan (hanya yang sudah diserahkan, hanya milik sendiri, pembukaan dicatat).

## Belum ada (di luar cakupan rancangan)

- Dokumen pajak resmi: e-Bupot, Formulir 1721-A1 yang diterbitkan DJP, dan pelaporan ke DJP. **Disengaja:** aplikasi tidak terhubung ke DJP dan tidak menyimpan kredensial DJP; ia hanya memberi data dan panduan langkah (bagian "Dari data bukti potong ke e-Bupot dan Coretax"). Berkas BPA1 (Fase 10) kini memuat kolom templat DJP (7 November 2024) yang dapat dihitung HRMS, tetapi **belum bisa langsung ditempel**: paspor, zakat, ID TKU, tanggal pemotongan, NPWP pemotong, pemberi kerja selanjutnya, nomor bukti potong sebelumnya, dan kode objek pajak selain pegawai tetap diisi manusia, dan arti kolom PPh Pasal 21 "diisi 0" belum dipastikan. Status K/I dan HB, insentif PPh 21 DTP, tarif P3B untuk PPh Pasal 26, pengkreditan PPh 26 saat menjadi subjek pajak dalam negeri, dan zakat tidak ada. Tambahan 20% tanpa NPWP/NIK belum diverifikasi (penerapannya pada tarif efektif bulanan belum diatur rinci); gross-up pada bulan penyelesaian tahun tidak punya contoh resmi; manfaat pinjaman bunga rendah bersandar pada nota dinas, bukan peraturan.
- **Penyedia EWA dan layanan OCR yang nyata.** Yang ada hanya kontrak `http_v1` (di bawah) dan adapter generiknya, diuji dengan peladen tiruan lokal. Izin usaha, perjanjian, dan layanan sungguhan adalah urusan perusahaan; belum ada yang dicoba terhadap penyedia nyata.
- **Aplikasi mobile ESS:** layar Tarik upah ada, tetapi **belum dijalankan di simulator atau perangkat nyata** (masuk SSO memerlukan akun pengguna, dan EWA mati di tenant dev); hanya tes widget, tes data, dan render dengan font asli. Tombol **Baca struk** di aplikasi **belum ada** karena aplikasi belum punya layar klaim reimbursement; yang ada hanya lapisan datanya. Ketukan lonceng membuka layar Tarik upah, bukan rincian satu penarikan, karena API notifikasi tidak membawa id.
- **Zona waktu tenant, sisa batas (Fase 11).** Pengaturan, tanggal bisnis di server, dan tampilan jam di web sudah ada (lihat bagian zona waktu di atas). Yang **belum**: aplikasi mobile ESS tidak diubah, jadi jam di layarnya masih menurut zona perangkat (tanggal yang dihitung server sudah menurut zona perusahaan; bidang `tenant.time_zone` di `/api/v1/hrms/context` disediakan untuk aplikasi); sorotan "hari ini" pada komponen kalender masih menurut zona peramban; absensi tanpa lokasi di zona di luar Indonesia jatuh ke WIB; tidak ada zona per karyawan; penjaga periode terkunci belum dicoba di peramban (hanya uji server dan uji halaman).
- Penarikan dilunasi di periode payroll yang memuat tanggal permintaannya (bukan bulan berikutnya); hanya penundaan yang menggesernya. Perkiraan BPJS dan PPh 21 dalam batas penarikan adalah perkiraan. Batas waktu 10 detik penyedia memakai kode bersama dengan pengiriman akuntansi dan belum punya uji khusus.
- Periode yang diserahkan sebelum titik akuntansi dibuat atau saat titik mati tidak dikirim otomatis, **disengaja** (agar data gaji lama tidak terkirim tanpa diminta); kirim lewat kartu "Belum pernah dikirim" di Selisih akuntansi (Fase 10). Titik akuntansi satu per tenant, satu penerima.
- **Uji peramban Fase 9** (lonceng, laporan dan CSV, panduan DJP, galat Kotak persetujuan, label tidak dibayarkan) dijalankan di Chromium; hasilnya di spesifikasi Fase 4-7 bagian "Uji peramban Fase 9". Server dev memasang alamat Vite LAN lama (`192.168.1.36`) yang sudah tidak ada; skrip uji menulis ulang ke `localhost` dan server dev tidak diubah.
- **Uji peramban sungguhan (Fase 8, 2026-12-16) dan batasnya.** Semua halaman Fase 4–7 dan alur utamanya dijalankan di Chromium sungguhan lewat Playwright pada tenant uji terpisah, dengan peladen tiruan lokal untuk `http_v1`; hasilnya ada di spesifikasi Fase 4–7 (bagian "Hasil uji peramban"). Yang **belum** teruji di peramban: penyedia EWA, layanan OCR, dan sistem akuntansi nyata (hanya `sandbox` dan peladen tiruan); batas waktu 10 detik penyedia EWA; rute bearer pengakuan periode; Safari/WebKit pada server dev (Vite mengiklankan `http://0.0.0.0:5173`, yang ditolak WebKit, sehingga halaman kosong; WebKit hanya diuji dengan alamat itu ditulis ulang ke `localhost`); alamat LAN (SSO menolak `redirect_uri` LAN: "alamat kembalinya tidak cocok"); perangkat nyata dan pembaca layar. Uji peramban dijalankan dengan skrip sementara di luar repositori karena Playwright tidak boleh menambah dependensi proyek.

## Architecture placement

- Backend owner: `src/domains/payroll`, `src/domains/reimbursement`, `src/domains/cash_advance`, `src/domains/earned_wage`.
- Frontend owner: `resources/js/domains/payroll`, `resources/js/domains/reimbursement`, `resources/js/domains/cash-advance`, `resources/js/domains/earned-wage`.
- Accounting/payroll provider adapter berada di `src/domains/integrations`; payroll domain hanya memakai contract/event.

## Fondasi

- HRMS adalah source of truth variabel HR, bukan mesin payroll/pajak final kecuali scope kontrak menyatakan demikian.
- Cutoff adalah state machine: open, preview, locked, exported, acknowledged, reopened by exception.
- Payroll input memakai immutable snapshot dan lineage; tidak ada perubahan silent setelah lock.

## Masterdata

- Payroll cutoff calendar, salary/effective movement, workday/attendance, leave/overtime variables.
- Reimbursement policy/category/limit, claim, receipt/OCR metadata, approved/payout state.
- Cash advance principal, tenor, installment, deduction, settlement.
- EWA eligibility/consent/provider reference, payslip, tax document, accounting mapping.

## Logika bisnis

1. Readiness checklist menunjukkan missing attendance, pending approval, unlinked employee, and unresolved exception.
2. Prorata dihitung dari effective-dated employment/salary/movement dan rule policy yang dipilih.
3. Reimbursement mengecek plafon, duplicate receipt, eligibility, approval, payout, dan tax treatment.
4. Kasbon membuat installment schedule dan payroll deduction; failed deduction menjadi reconciliation exception.
5. Lock membekukan snapshot; reopen harus permission khusus, reason, compensating audit, dan new version.
6. EWA hanya melalui provider contract, consent, limit, affordability, repayment, dan failure handling.

## Integrasi & pelaporan

- API: `/payroll-sync/{cutoff_period}/lock`, report run, secure payslip/tax document download.
- Export payroll/accounting memakai versioned contract, idempotency, acknowledgement, retry/DLQ, dan reconciliation.
- Events: cutoff locked, export created, export acknowledged, payout failed, deduction reconciled.
- Reports: cutoff readiness, payroll rework, overtime cost, unpaid leave, reimbursement aging/limit, cash advance outstanding, EWA exposure, accounting variance.

## Goals penerapan

- Payroll cut-off tidak lagi bergantung pada gabungan Excel manual.
- Setiap amount dapat ditelusuri ke source event, rule version, approval, dan snapshot.
- Tidak ada data baru masuk lock tanpa exception workflow.
- Finance menerima export yang idempotent dan dapat direkonsiliasi.

## Dokumentasi penggunaan

### HR/Finance

0. (Sekali, oleh pemegang `statutory.manage`) Buka **Penggajian > Tarif BPJS dan pajak**, muat tarif bawaan, periksa sumber dan tanda verifikasinya, pilih kelas risiko JKK, lalu nyalakan perhitungan. Isi status PTKP semua karyawan di **Pajak karyawan** dan catat hari raya di **Hari raya THR**. Tanpa status PTKP, periode tidak bisa dikunci.
1. Buka cutoff readiness dashboard.
2. Selesaikan exception dan pending approval.
3. Preview variables/prorata, minta four-eyes approval.
4. Lock cutoff, export, tunggu acknowledgement, lalu monitor reconciliation.

#### Menyambungkan sistem akuntansi (Finance dan administrator)

1. Pemegang `integrations.manage` membuka **Administrasi > Titik akuntansi**, mengisi alamat https penerima, menekan **Buat acak** (atau mengisi rahasia sendiri, paling sedikit 24 karakter), menyalin rahasianya ke sistem akuntansi, lalu menyimpan. Setelah disimpan rahasia tidak tampil lagi; mengosongkannya berarti tetap memakai yang tersimpan, mengisinya berarti menggantinya.
2. **Kirim pesan uji** mengirim satu pesan bertanda tangan (`hrms.integrations.ping.v1`) tanpa percobaan ulang. Penerima menjawab 2xx bila siap.
3. Setiap kali periode diserahkan ke Finance, aplikasi membuat satu pengiriman `hrms.payroll.cutoff_exported.v1` dan scheduler mengirimnya dalam semenit. Lihat hasilnya di **Antrean kiriman** dan di halaman periode.
4. Penerima mengakui periode dengan memanggil API di bawah. Pengiriman diterima belum berarti diakui.
5. Pengiriman yang gagal enam kali masuk antrean gagal dan membuka pengecualian di periodenya; **Kirim ulang** setelah penerima pulih.
6. Periode yang diserahkan **sebelum** titik akuntansi ada, atau saat titik mati, tidak dikirim sendiri. Buka **Selisih akuntansi**: kartu **Belum pernah dikirim** mendaftarnya, dan tombol **Kirim** mengirimnya satu kali (kunci sama dengan serah aslinya, jadi tidak pernah dobel). Bila titik belum ada atau mati, tidak ada yang dikirim dan halaman menyebut alasannya. Periode yang sudah diakui Finance tidak ikut.

#### Penarikan upah lebih awal (Finance dan administrator)

1. Pemegang `permissions.manage` memberi `earned_wage.manage` kepada orang yang berwenang (izin ini tidak ada di peran bawaan). Perusahaan lebih dulu memegang izin dan perjanjian dengan penyedia EWA.
2. Buka **Penggajian > Aturan penarikan upah**: isi batas dan biaya, pilih penyedia. `Uji coba` tidak mengirim apa pun (jawabannya bisa dipilih dibayarkan, ditolak, atau tidak diketahui). `Penyedia sendiri (http_v1)` butuh alamat https dan rahasia penandatangan (paling sedikit 24 karakter, tidak tampil lagi setelah disimpan), lalu centang pernyataan dan nyalakan. Biaya persen ditulis dalam basis poin (150 = 1,5%, paling banyak 1000).
3. Karyawan menarik lewat **Tarik upah**. Penarikan yang melebihi batas ditolak sebelum dikirim.
4. **Antrean penarikan upah** memuat penarikan yang tidak dibayarkan (ditolak atau tidak pernah diterima penyedia) atau belum jelas hasilnya. Untuk yang belum jelas: **Tanya lagi** ke penyedia, atau setelah memastikan sendiri **Catat hasil** (dibayarkan atau tidak, dengan catatan). Yang ditolak ditutup dengan catatan. Jangan mengirim ulang manual untuk jumlah yang sama.
5. Saat periode payroll disusun, penarikan yang sudah dibayarkan menjadi baris negatif "Pengembalian penarikan upah lebih awal". Penarikan yang hasilnya belum diketahui tidak dipotong dan membuat peringatan kesiapan. Potongan yang kurang membuka pengecualian di periode: geser ke periode berikutnya atau bebaskan dengan alasan.
6. **Eksposur penarikan upah** menampilkan yang sudah dicairkan dan belum dipotong, per periode dan per karyawan, dengan unduhan CSV.

**Kontrak penyedia EWA `http_v1`** (`hrms.earned_wage.provider.v1`). HRMS memanggil `POST` ke alamat penyedia; penyedia harus idempoten menurut `reference`.

| Panggilan | Badan JSON |
|---|---|
| Membayar | `{"contract":"hrms.earned_wage.provider.v1","action":"create","reference":"<id penarikan unik>","amount":500000,"currency":"IDR","employee":{"number":"E-1","name":"Budi Santoso"}}` |
| Menanyakan | `{"contract":"hrms.earned_wage.provider.v1","action":"status","reference":"<id yang sama>"}` |

Header: `Idempotency-Key` = `reference` (sama di semua percobaan), `X-Hrms-Event` (`hrms.earned_wage.disbursement.v1` untuk membayar, `hrms.earned_wage.status.v1` untuk menanyakan), `X-Hrms-Timestamp` (detik Unix), `X-Hrms-Signature` = `sha256=` diikuti heksadesimal HMAC-SHA256 dengan rahasia atas `"{timestamp}.{badan mentah}"` (sama dengan penandatanganan pengiriman akuntansi; penerima menghitung ulang atas badan mentah), dan `X-Correlation-Id`. Hanya https (http hanya ke loopback di luar produksi), redirect tidak diikuti, batas waktu 10 detik, jawaban paling besar 256 KiB, dan di produksi alamat ke jaringan internal ditolak.

Jawaban 2xx berbadan JSON `{"contract":"hrms.earned_wage.provider.v1","status":"paid"|"failed"|"pending"|"not_found","provider_reference":"<opsional, paling 100 karakter>"}`:

| Jawaban | Arti bagi HRMS |
|---|---|
| Membayar, `paid` | `paid`; `provider_reference` dicatat |
| Membayar, `failed`, atau 4xx selain 408, 425, 429 | `failed` untuk selamanya; tidak dipotong dari gaji; masuk antrean |
| Membayar, `pending`, 5xx, 408, 425, 429, salah kontrak, tidak ada jawaban, atau lewat 10 detik | `unknown`; uang mungkin sudah keluar, jadi **tidak dikirim ulang buta**: ditanyakan lebih dulu |
| Menanyakan, `paid` atau `failed` | Menjadi `paid` atau `failed` |
| Menanyakan, `pending` | Tetap menunggu, ditanyakan lagi nanti |
| Menanyakan, HTTP 404 atau `not_found` | Penyedia tidak pernah menerimanya: dikirim ulang dengan `reference` yang sama, paling banyak 3 kali |
| Menanyakan, jawaban lain | Tetap `unknown` |

Galat yang disimpan dan ditampilkan adalah kalimat tetap ("Penyedia menolak penarikan ini", "Penyedia tidak dapat dihubungi", dan sejenisnya); alamat, jalur, rahasia, dan isi balasan penyedia tidak pernah disimpan.

**Rute bearer penarikan upah.** Semua memakai `Authorization: Bearer <token SSO>`, throttle 60 per menit seperti rute bearer lain, dan hanya melayani data milik pemegang token (penarikan orang lain 404; tanpa token 401; tanpa izin karyawan 403). Bentuk lengkap ada di `docs/03_API_Specifications/openapi_hrms_core.yaml`.

| Rute | Fungsi |
|---|---|
| `GET /api/v1/hrms/earned-wage` | Posisi saya: apakah fitur menyala, syarat berversi (`terms.version`, `terms.lines`), persetujuan saya, batas yang bisa ditarik (`available`), alasan bila terblokir (`blocked`), dan 50 penarikan terakhir |
| `POST /api/v1/hrms/earned-wage/consents` | Menyetujui syarat; badan `{"terms_version": <versi yang dibaca>}`; versi yang sudah usang ditolak 422 |
| `POST /api/v1/hrms/earned-wage/withdrawals` | Menarik; badan `{"amount": 500000}`; **wajib** `Idempotency-Key` (16 sampai 255 karakter): kunci dan badan yang sama mengembalikan hasil yang sama dengan header `idempotent-replayed`, kunci sama dengan badan lain 409 `idempotency_conflict`. Hasilnya `paid`, `failed`, atau `unknown`; `unknown` jangan dikirim ulang dengan kunci baru |
| `GET /api/v1/hrms/earned-wage/withdrawals` dan `/{id}` | Riwayat dan rincian milik sendiri |
| `POST /api/v1/hrms/reimbursements/receipt-readings` | Mengirim berkas struk (multipart bidang `receipt`, 5 MB, pdf/jpg/png) dan menerima **usulan** toko, tanggal, total, keyakinan; tidak membuat klaim |

Respons memuat status, jumlah, biaya, dan `message` berupa kalimat tetap; tidak ada referensi penyedia, alamat, rahasia, atau isi balasan penyedia.

**Aturan lonceng penarikan upah.** Keadaan yang membunyikan lonceng: `unknown` dan `failed` ke pemegang `earned_wage.manage` (kecuali karyawan yang menariknya dan orang yang memicunya), `paid` dan `failed` ke karyawan yang menarik. Kunci dedupe per penarikan (`earned_wage:{id}:unknown`, `:failed`, `:paid:self`, `:failed:self`). Jenis email lonceng ini adalah "other", yang tidak dikirim lewat email secara bawaan; lonceng tampil di aplikasi web dan mobile.

**Laporan payroll per periode.** `/payroll/reports` memuat kolom Penarikan upah (total yang dipotong di snapshot periode itu); **Unduh CSV** memuat satu baris per karyawan per periode ditambah baris "Total periode", dengan sel lewat `safe_cell`.

#### Pembaca struk (administrator)

1. Pemegang `integrations.manage` membuka **Administrasi > Pembaca struk**, memilih penyedia (`Uji coba`, atau `Layanan sendiri (http_v1)` dengan alamat https dan rahasia), mencentang pernyataan bahwa berkas struk boleh dikirim ke penyedia itu, dan menyalakan. Selama mati tidak ada berkas yang dikirim dan tombol Baca struk tidak tampil di formulir klaim.
2. Setiap berkas yang dikirim tercatat di audit (penyedia, host, SHA-256, jumlah byte), tidak dengan isinya.

**Kontrak pembaca struk `http_v1`** (`hrms.receipt.reader.v1`). `POST` ke alamat pembaca dengan badan JSON `{"contract":"hrms.receipt.reader.v1","file":{"name":"receipt.pdf","mime":"application/pdf","size":2048,"sha256":"<hex>","content_base64":"<berkas>"}}`. Nama berkas selalu `receipt.pdf`, `receipt.jpg`, atau `receipt.png` (nama asli karyawan tidak dikirim). Header: `Idempotency-Key` = `receipt:<sha256>`, `X-Hrms-Event` = `hrms.receipt.read.v1`, `X-Hrms-Timestamp`, `X-Hrms-Signature` (penandatanganan sama dengan di atas), `X-Correlation-Id`. Batas transportasi sama: https, tanpa redirect, 10 detik, jawaban paling besar 256 KiB, anti-SSRF di produksi.

Jawaban 2xx berbadan JSON `{"contract":"hrms.receipt.reader.v1","merchant":"Toko Maju","date":"2026-12-10","total":125000,"confidence":0.93}`, semua bagian opsional. Bagian yang tidak sesuai ditinggalkan, bukan ditebak: `date` harus `YYYY-MM-DD`, `total` bilangan bulat rupiah 1 sampai 1.000.000.000.000, `confidence` 0 sampai 1, `merchant` dipotong 150 karakter. Selain 2xx, salah kontrak, atau tidak terbaca: pembacaan gagal, formulir tetap seperti semula, klaim tetap bisa diajukan.

**Kontrak pengiriman (HRMS ke akuntansi).** `POST` ke alamat titik dengan badan JSON `{event_id, name, tenant_id, subject, occurred_at, correlation_id, payload}`; `payload` memuat `period`, `version`, `total`, `contract`, `acknowledgement_path`, dan `document` (berkas serah utuh). Header:

| Header | Isi |
|---|---|
| `idempotency-key` | Kunci serah `<tenant>:<periode>:v<versi>`, sama di semua percobaan; catat sekali per kunci |
| `x-hrms-event` | Nama peristiwa |
| `x-hrms-timestamp` | Detik Unix saat percobaan dikirim |
| `x-hrms-signature` | `sha256=` diikuti heksadesimal HMAC-SHA256 dengan rahasia titik atas `"{x-hrms-timestamp}.{badan mentah}"` |
| `x-correlation-id` | Penelusuran |

Penerima menghitung ulang tanda tangan atas **badan mentah persis seperti diterima** (jangan diurai lalu dibentuk ulang), membandingkannya dengan waktu konstan, dan menolak timestamp yang terlalu lama. Contoh (dijalankan oleh tes `the_documented_example_gives_the_documented_signature`):

```
rahasia   = rahasia-penandatangan-akuntansi-01
timestamp = 1765800000
badan     = {"event_id":"0d8d7c1e-6a0f-4f6e-9a7b-2f6a1b8c9d10","name":"hrms.payroll.cutoff_exported.v1","payload":{"period":"2026-12","total":16250000},"subject":"payroll:2026-12","tenant_id":"6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11"}
tanda tangan = sha256=3358246fed9fd61ea79b8b68859f46130f7c7621185f6c2d6956f2651e85fd1d
```

Setara di shell: `printf '%s.%s' "$TIMESTAMP" "$BODY" | openssl dgst -sha256 -hmac "$SECRET"`. Balasan 2xx berarti diterima; selain itu (atau tanpa balasan dalam 10 detik) dicoba lagi. Redirect tidak diikuti.

**Kontrak pengakuan (akuntansi ke HRMS).** `POST /api/v1/hrms/payroll/exports/{idempotency_key}/acknowledgement` dengan `Authorization: Bearer <token SSO>` (pemegang `payroll.manage`) dan `Idempotency-Key`, badan `{"provider_reference": "ACC-2026-12-001", "total": 16250000}`.

| Hasil | Arti |
|---|---|
| `200` `data.replayed: false` | Diakui; periode menjadi `acknowledged` |
| `200` `data.replayed: true` | Referensi yang sama sudah tercatat; tidak ada yang ditulis |
| `401` | Token tidak ada atau tidak sah |
| `403` | Tanpa izin `payroll.manage` di tenant itu |
| `404 not_found` | Kunci tidak ada di tenant pemanggil (juga untuk kunci tenant lain) |
| `409 export_mismatch` | Total berbeda dari snapshot; pengecualian dibuka, periode tetap `exported` |
| `409 export_superseded` | Periode dibuka kembali; berkas versi itu sudah digantikan |
| `409 not_exported` | Periode belum diserahkan |
| `409 duplicate_acknowledgement` | Periode sudah diakui dengan referensi lain |
| `422 validation_failed` | `provider_reference` kosong |
| `429` | Terlalu sering |

#### Dari data bukti potong ke e-Bupot dan Coretax (HR/Finance dan orang pajak perusahaan)

Panduan yang sama ada di halaman **Penggajian > Data bukti potong** (kartu "Dari berkas ini ke e-Bupot dan Coretax"). **HRMS tidak terhubung ke DJP, tidak menyimpan nama pengguna, kata sandi, kode otorisasi, atau sertifikat DJP, dan tidak pernah menandatangani, mengunggah, melapor, atau menyetor.** CSV dari HRMS bukan bukti potong, bukan e-Bupot, dan bukan berkas impor resmi DJP; ia hanya data bantu bagi orang yang mengisi di sistem DJP. Sumber dibaca pada **2026-12-16**; hal yang tidak dapat dipastikan dari sumber resmi ditandai "periksa ke DJP" dan tidak ditulis sebagai pasti.

**Latar.** DJP memindahkan penerbitan bukti pemotongan ke modul eBupot di Coretax. PER-11/PJ/2025 (22 Mei 2025) mengatur bukti pemotongan PPh Pasal 21/26 lewat formulir BPA1 (pegawai tetap atau penerima pensiun berkala yang dipotong dengan masa pajak terakhir), BPA2, BP21, dan BP26. Bukti potong A1 diberikan kepada penerima paling lama satu bulan setelah Masa Pajak terakhir berakhir. SPT Masa PPh 21/26 dilaporkan paling lama 20 hari setelah Masa Pajak berakhir, dan PPh 21 disetor paling lambat tanggal 15 bulan berikutnya (PMK 81/2024 Pasal 94 ayat 2; bukan tanggal 10 seperti aturan lama). Peraturan ini diubah beberapa kali (misalnya PER-12/PJ/2026); tanggal berlaku dan isinya **periksa ke DJP**.

**Langkah.**

1. *Di HRMS:* kunci semua periode tahun pajak itu (Desember atau bulan terakhir bekerja ikut), lengkapi NPWP dan NIK karyawan, lalu unduh CSV di halaman Data bukti potong: **Unduh data untuk templat BPA1** (kolom berurutan seperti lembar DATA templat; empat kolom terakhir bukan milik templat, hapus sebelum menempel) dan **Unduh angka setahun** (kolom seperti Formulir 1721-A1, sebagai pembanding).
2. *Periksa sebelum dipakai:* NIK atau NPWP tiap karyawan sesuai kartunya (Coretax memeriksanya ke DJP), status PTKP sesuai keadaan 1 Januari (K/2, TK/0, dan sebagainya), jumlah baris sama dengan jumlah karyawan, bruto sama dengan gaji yang dibayarkan. Angka hitungan HRMS (biaya jabatan, neto, PTKP, PKP, PPh 21 terutang) adalah **pembanding**; Coretax menghitung sendiri, dan bila berbeda yang berlaku adalah hasil sistem DJP.
3. *Siapa yang masuk:* pemotong adalah perusahaan. Yang masuk ke Coretax adalah wakil wajib pajak atau kuasa yang ditunjuk, dengan akunnya sendiri, dan ia harus punya Kode Otorisasi DJP atau Sertifikat Elektronik untuk menandatangani (PER-11/PJ/2025, lampiran bagian "Prasyarat Penggunaan Modul eBupot"). Cara mengajukannya: halaman DJP "Bagaimana mendapat kode otorisasi" (di Sumber). Cara menunjuk penandatangan untuk badan di layar saat ini: **periksa ke DJP**.
4. *Siapkan berkas impor:* unduh templat atau converter Excel ke XML untuk BPA1 dari halaman DJP "Template XML dan Converter Excel ke XML", isi lembar DATA (lihat pemetaan di bawah), lalu ekspor ke XML dengan Microsoft Excel desktop. Cek halaman unduhan untuk versi converter terbaru; versi BPA1 yang tercatat saat dibaca bertanggal 7 November 2024, apakah ada yang lebih baru untuk tahun pajak ini: **periksa ke DJP**.
5. *Di Coretax (oleh manusia):* modul eBupot, jenis bukti potong A1, impor XML, periksa hasil validasi, perbaiki yang ditolak, terbitkan dengan tanda tangan elektronik. Nama persis menu dan tombol: **periksa ke DJP**.
6. *Serahkan, lapor, dan setor:* beri bukti potong kepada karyawan, isi dan sampaikan SPT Masa PPh 21/26, dan bayar dengan kode billing yang diterbitkan sistem. Simpan XML, bukti impor, bukti potong, dan bukti setor.

**Pemetaan berkas BPA1 HRMS ke templat impor BPA1 DJP.** Nama isian dikutip dari templat resmi DJP (halaman Template XML, converter diperbarui 7 November 2024, lembar DATA kolom B sampai AB); periksa versi templat yang Anda unduh.

| Kolom berkas BPA1 HRMS | Isian di templat DJP | Diisi |
|---|---|---|
| Pemberi Kerja Selanjutnya | WorkForSecondEmployer | Kosong: manusia |
| Masa Pajak Awal, Masa Pajak Akhir | TaxPeriodMonthStart, TaxPeriodMonthEnd | Bulan pertama dan terakhir yang kena PPh 21 di HRMS pada tahun itu (untuk disetahunkan: bulan sebagai subjek pajak dalam negeri) |
| Tahun Pajak | Tahun Pajak | Langsung |
| WNI/WNA | CounterpartOpt (Resident atau Foreign) | Dari tanda WNA di halaman Pajak karyawan |
| No. Paspor | No. Paspor | Kosong: HRMS tidak menyimpannya |
| NPWP/NIK | CounterpartTin | NIK bila ada, kalau tidak NPWP (templat menyuruh NIK); kosong dan ditandai bila keduanya kosong |
| Status PTKP | Status PTKP | TK/0 sampai K/3; HB tidak didukung |
| Posisi | Posisi | Jabatan di data karyawan |
| Kode Objek Pajak | Kode Objek Pajak | Selalu 21-100-01 (pegawai tetap): **periksa** untuk pegawai tidak tetap, pensiunan, atau daerah tertentu |
| Status Bukti Potong, Jumlah Bulan Bekerja | FullYear, PartialYear, Annualized | FullYear bila Januari sampai Desember; Annualized bila dihitung ulang setahun (jumlah bulan diisi); selain itu PartialYear |
| Gaji/Pensiun/JHT/THT | SalaryPensionJhtTht | Upah pokok dikurangi cuti tanpa upah, dari periode terkunci |
| Opsi Gross Up, Tunjangan PPh | Opsi Gross Up, Tunjangan PPh | Yes bila digross-up di HRMS; tunjangan 0 (templat mengabaikannya bila Yes) dan kolom penghasilan tidak memuat tunjangan itu |
| Tunjangan Lainnya, Uang Lembur | Tunjangan Lainnya/Lembur | Lembur dan klaim yang dikenai pajak |
| Honorarium | Honorarium | Selalu 0 |
| Asuransi yang Dibayar Pemberi Kerja | InsurancePaidByEmployer | Iuran Kesehatan, JKK, JKM dari perusahaan |
| Natura dan Kenikmatan | Natura | Manfaat pinjaman bunga rendah bila diaktifkan; **periksa** apakah masuk kolom ini |
| Tantiem, Bonus, Gratifikasi, THR | Tantiem, Bonus, Gratifikasi, THR | THR |
| Iuran Pensiun atau Biaya THT/JHT | Iuran Pensiun atau Biaya THT/JHT | JHT dan JP bagian karyawan |
| Zakat/Sumbangan Keagamaan | Zakat | Kosong: HRMS tidak mencatat zakat |
| Nomor Bukti Potong Sebelumnya | Nomor Bukti Potong Sebelumnya | Kosong: manusia |
| Fasilitas Pajak | N/A, DTP, ETC | Selalu N/A |
| PPh Pasal 21 | Article21IncomeTax | Selalu 0 karena templat menulis "diisi 0"; **periksa**. Yang dipotong HRMS ada di kolom pembanding |
| ID TKU Pemotong, Tanggal Pemotongan | ID TKU Pemotong, Tanggal Pemotongan | Kosong: manusia |
| (Bukan kolom templat) Nomor karyawan, Nama, PPh 21 yang dipotong menurut HRMS, Yang harus diperiksa | Tidak ada | Untuk mencocokkan baris dan membandingkan; hapus sebelum menempel |

Jumlah kolom penghasilan (gaji, lembur dan klaim, asuransi, natura, THR) dibandingkan dengan bruto yang dipakai menghitung pajak; bila berbeda, kolom terakhir baris itu menyebutnya. Karyawan yang dikenai **PPh Pasal 26** tidak ada di berkas (bukti potongnya bukan BPA1). Diisi orang di templat: NPWP pemotong (sel A1) dan ID TKU pemotong; tanggal pemotongan; paspor; pemberi kerja selanjutnya; nomor bukti potong sebelumnya; zakat.

**Berkas angka setahun** (kolom seperti Formulir 1721-A1; tidak berubah): Tahun pajak, Nomor karyawan, Nama, NPWP, NIK, Status PTKP, Penghasilan bruto setahun, Biaya jabatan, Iuran pensiun dan hari tua, Penghasilan neto, PTKP, Penghasilan kena pajak, PPh 21 terutang setahun, PPh 21 dipotong setahun, Catatan. Pakai sebagai pembanding terhadap hasil Coretax. Untuk tahun yang disetahunkan (subjek pajak dalam negeri kurang dari 12 bulan), PKP adalah PKP dari neto yang disetahunkan dan "terutang" sudah diproporsikan.

**Tidak dapat dipastikan dari sumber resmi (periksa ke DJP; Kring Pajak 1500200, www.pajak.go.id):** tanggal berhentinya aplikasi e-Bupot 21/26 yang lama; nama menu dan tombol Coretax saat ini; batas baris atau ukuran per impor; versi converter BPA1 untuk tahun pajak ini; arti "diisi 0"; apakah tambahan 20% tanpa NPWP/NIK berlaku pada tarif efektif bulanan; apakah manfaat pinjaman bunga rendah masuk kolom Natura; perubahan PTKP, tarif efektif bulanan, dan insentif PPh 21 DTP untuk tahun pajak ini; isi dan tanggal berlaku peraturan yang mengubah PER-11/PJ/2025 dan PMK 81/2024; cara penunjukan penandatangan badan.

**Sumber (dibaca 2026-12-16).** Resmi: PER-11/PJ/2025 (https://jdih.kemenkeu.go.id/dok/per-11pj2025/files; salinan di pajak.go.id tidak dapat dibuka saat dibaca); PMK 81/2024 (https://peraturan.bpk.go.id/Details/306614/pmk-no-81-tahun-2024); halaman DJP Template XML dan Converter Excel ke XML (https://www.pajak.go.id/en/get-to-know-coretax/annual-tax-return/xml-template); Panduan Converter Excel to XML (https://www.pajak.go.id/media/user-manual-convert-excel-to-xml-bf160050); Coretaxpedia kode otorisasi, diperbarui 30 September 2025 (https://pajak.go.id/coretaxpedia/bagaimana-mendapat-kode-otorisasi); Pengumuman DJP 10 Maret 2026 tentang penerbitan bukti potong untuk SPT Tahunan (https://pajak.go.id/id/pengumuman/imbauan-penerbitan-bukti-potong-pajak-penghasilan-dalam-rangka-pelaporan-spt-tahunan); PMK 168/2023 (https://peraturan.go.id/files/permenkeu-no-168-tahun-2023.pdf). Sekunder (hanya petunjuk): DDTCNews 12 April 2026 tentang batas bayar dan lapor SPT Masa PPh 21.

### Employee

- **Tarik upah (web atau aplikasi mobile ESS, Akun > Layanan):** buka **Tarik upah**, baca syarat (batas, biaya, cara pemotongan) dan setujui, lalu isi jumlah. Anda melihat upah yang sudah terhasil, jumlah yang bisa ditarik sekarang, dan status tiap penarikan. Yang ditarik dipotong dari slip gaji periode itu; penarikan yang tidak dibayarkan (berlabel "Tidak dibayarkan") tidak dipotong. Anda mendapat lonceng saat penarikan dibayarkan atau tidak dibayarkan. Jangan menarik ulang bila statusnya masih "Hasil belum diketahui"; status diperbarui otomatis. Di aplikasi mobile formulir terkunci selama masih ada penarikan yang hasilnya belum diketahui.
- **Baca struk:** bila perusahaan menyalakannya, tombol **Baca struk** di formulir klaim mengusulkan toko, tanggal, dan total dari struk. Itu usulan mesin: periksa, lalu tekan Pakai usulan bila benar. Struk Anda dikirim ke penyedia pembaca yang dipilih perusahaan.
- Slip gaji periode yang dihitung dengan BPJS dan PPh 21 menampilkan pendapatan, potongan, dan bersih; tekan **Cetak atau simpan PDF** dan pilih Simpan sebagai PDF di dialog cetak. Slip ini bukan dokumen DJP.
- Ajukan reimbursement/kasbon, lihat status dan cicilan, unduh payslip/tax document melalui portal SSO.
- Klaim yang disetujui lebih kecil menampilkan jumlah diajukan, jumlah disetujui, dan alasannya. Kasbon berbunga menampilkan perkiraan bunga di formulir, pokok dan bunga tiap cicilan, dan jumlah pelunasan hari ini.

### Penyetuju

- Bila struk dibaca pembaca, klaim memuat cek **Hasil baca struk (usulan mesin)**. Cek **Total struk dan klaim** berstatus peringatan bila total terbaca berbeda lebih dari 1% dari jumlah klaim; periksa berkas struknya sendiri, klaim tidak ditahan.
- Di Kotak persetujuan, klaim reimbursement punya kolom jumlah: kosong berarti disetujui sebesar yang diajukan; isi lebih kecil dan tulis alasannya untuk menyetujui sebagian.

### Troubleshooting

- Lock ditolak: cek pending approval, missing attendance, prior lock, atau permission.
- Pengiriman tidak sampai: lihat **Antrean kiriman** (status, jumlah percobaan, alasan gagal). Alasan memakai kalimat tetap, bukan isi jawaban penerima; cek log penerima dengan `idempotency-key`. Alamat yang mengarah ke jaringan internal ditolak di produksi. Bila penerima mengirim redirect, perbarui alamat di titik akuntansi, karena redirect tidak diikuti.
- Tanda tangan ditolak penerima: pastikan memakai badan mentah, rahasia yang sama dengan titik, dan `x-hrms-timestamp` dari header yang sama. Ganti rahasia di titik dan di penerima bersamaan.
- Selisih akuntansi: buka **Selisih akuntansi** untuk melihat total diserahkan, diakui, dan umur pengecualian per periode; unduh CSV untuk rapat tutup buku.
- Export mismatch: gunakan snapshot/correlation ID dan reconciliation, bukan re-export blind.
- Penarikan upah "Hasil belum diketahui": tunggu pembaruan otomatis (lima menit) atau buka rinciannya dan **Tanya penyedia lagi**. Bila penyedia tidak menjawab, pastikan ke penyedia lalu **Catat hasil**. Periode dengan penarikan yang belum diketahui hasilnya menampilkan peringatan kesiapan dan penarikan itu tidak dipotong.
- Pembaca struk gagal: formulir klaim menampilkan "belum bisa dibaca"; klaim tetap bisa diajukan. Cek alamat, rahasia, dan jawaban penyedia sesuai kontrak; alasannya tidak disimpan selain kalimat tetap.
- Receipt sensitif: pastikan object reference, classification, expiry, dan access audit.


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [x] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [x] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [x] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [x] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key. (Tidak ada job baru; peristiwa outbox membawa correlation ID dan kunci idempotensi.)
- [x] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [x] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [x] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
