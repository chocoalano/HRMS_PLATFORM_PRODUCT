# Laporan Perburuan Bug HRMS

Tanggal: 17–18 Desember 2026. Cakupan: seluruh aplikasi HRMS.

## 1. Ringkasan

69 temuan, **semuanya terkonfirmasi dan diperbaiki**.

| Batch | Wilayah | Kritis | Tinggi | Sedang | Rendah | Total |
|---|---|---:|---:|---:|---:|---:|
| 1 | Cuti, lembur, payroll, kasbon, klaim | 1 | 5 | 5 | 4 | 15 |
| 2 | Kinerja | – | 1 | 3 | 8 | 12 |
| 3 | Rekrutmen (ATS), onboarding, persetujuan | – | 1 | 4 | 7 | 12 |
| 4 | Karyawan, organisasi, integrasi | – | 1 | 3 | 8 | 12 |
| 5 | Absensi, jadwal, kiosk, fondasi | – | 1 | – | 6 | 7 |
| 6 | LMS | – | – | 3 | 8 | 11 |
| | **Jumlah** | **1** | **9** | **18** | **41** | **69** |

**Cara kerja.** Tes penuh sebelum perburuan: `cargo test` 1402 lulus, `npm test` 564 lulus (setelah satu kontrol native `<fieldset>` di halaman kuis diganti). Temuan lalu dicari dengan membaca kode (tanpa mengubah apa pun), per wilayah. Saat diperbaiki, tiap temuan direproduksi dulu dengan tes yang gagal, baru akar masalahnya diperbaiki. Pengecualian ada di bagian 6.

**Hasil akhir** ada di bagian 7.

Rincian teknis per temuan (berkas, nomor baris, nama tes):
[batch 1](2026-12-17-bug-hunt/hasil-1-cuti-payroll.md),
[batch 2](2026-12-17-bug-hunt/hasil-2-kinerja.md),
[batch 3](2026-12-17-bug-hunt/hasil-3-ats-persetujuan.md),
[batch 4](2026-12-17-bug-hunt/hasil-4-karyawan-organisasi.md),
[batch 5](2026-12-17-bug-hunt/hasil-5-absensi-fondasi.md),
[batch 6](2026-12-17-bug-hunt/hasil-6-lms.md).

## 2. Yang perlu Anda lakukan

1. **Periksa data lama.** Perbaikan tidak mengoreksi akibat yang sudah terjadi:
   - lembur atau cuti tanpa gaji yang terlewat oleh periode payroll terkunci;
   - cuti tahunan yang diberikan dua kali, dan saldo cuti yang terhapus atau hangus keliru;
   - nomor telepon luar negeri kandidat yang sudah berubah menjadi 628…;
   - penawaran kerja yang masih terbuka pada lamaran yang sudah dikonversi;
   - departemen atau jabatan yang diganti nama sebelum perbaikan (pengumuman dan aturan pelatihannya tetap lepas);
   - penilaian atasan yang sudah hilang pada siklus kinerja yang sedang berjalan;
   - penugasan kursus yang sudah "selesai sekaligus dibatalkan".
2. **Migrasi.** Enam migrasi baru sudah diterapkan ke tenant dev (`260000`, `270000`, `280000` dari perburuan bug; `2026_12_18_100000`, `110000`, dan `120000` dari tujuh keputusan dan penutupan celahnya). Tenant lain perlu `tenants:migrate`.
3. **Nyalakan ulang server dev** bila belum memuat kode baru. Pemantau server SSO-AUTH hanya memperhatikan folder SSO-AUTH.
4. **Pasang ulang connector mesin absensi** di komputer kantor. Berkas log yang sudah terlanjur ditandai "terbaca" oleh bug lama perlu di-`touch` atau diekspor ulang.
5. **Belum ada commit.** Seluruh perubahan ada di branch `feat/hrms` dan belum di-commit.

## 3. Daftar perbaikan

### Batch 1 — Cuti, lembur, payroll, kasbon, klaim

| # | Tingkat | Masalah | Perbaikan |
|---|---|---|---|
| 1 | **Kritis** | Penguncian payroll membekukan pratinjau lama; lembur, gaji, atau karyawan baru setelah pratinjau tidak ikut | Saat dikunci periode disusun ulang; ditolak bila berbeda dari pratinjau |
| 2 | Tinggi | Lembur dan cuti tanpa gaji untuk tanggal di periode terkunci hilang (tidak pernah dibayar atau dipotong) | Pengajuan, persetujuan, dan pembatalan ditolak di periode terkunci, diekspor, atau diakui |
| 3 | Tinggi | Mengganti tanggal cut-off menghitung hari dua kali atau melewatkannya | Periode yang sudah tetap mempertahankan tanggalnya; tetangganya disesuaikan |
| 4 | Tinggi | Memperketat aturan carry-over di tengah tahun langsung menghapus saldo (tes: −12 hari) | Aturan baru berlaku sejak hari diubah; tahun berjalan tidak tersentuh |
| 5 | Tinggi | Kedaluwarsa cuti bawaan memakai tanggal persetujuan, bukan tanggal cuti | Cuti dibukukan pada tanggalnya; hangus menunggu pengajuan yang tertunda |
| 6 | Tinggi | Pemeriksaan kasbon memperlihatkan batas pinjaman, sehingga gaji bisa dihitung | Hanya "pokok, masih dalam batas"; data lama dibersihkan migrasi |
| 7 | Sedang | Pelunasan dini bisa berbenturan dengan penguncian dan menagih dua kali | Angsuran yang sudah diambil periode tidak bisa dilunasi di samping |
| 8 | Sedang | Membuka ulang periode lama memindahkan klaim dan angsurannya ke periode baru | Periode berikutnya tidak bisa dikunci selagi periode lama terbuka lagi |
| 9 | Sedang | Ganti akrual tahunan/bulanan di tengah tahun memberi jatah dua kali | Jatah satu tahun hanya diberikan sekali |
| 10 | Sedang | Kasbon bisa dicairkan ke karyawan yang sudah keluar | Ditolak; tugas per jam baru `cash-advances:close-departed` |
| 11 | Sedang | Lembur membayar jeda antara dua sesi kehadiran (tes: 240 menit, seharusnya 60) | Jeda tidak dihitung |
| 12 | Rendah | Cuti bersama hilang bila bertabrakan dengan pengajuan tertunda | Dipotong setelah pengajuan itu gugur |
| 13 | Rendah | Pengecualian "potongan gagal" bisa terbuka selamanya | Ditutup saat kasbon dilunasi; yang sudah macet dibereskan migrasi |
| 14 | Rendah | Pengakuan ulang akuntansi diterima walau totalnya berbeda | Ditolak (API: 409) |
| 15 | Rendah | Struk yang sama bisa diklaim dua karyawan sekaligus | Kunci per struk |

### Batch 2 — Kinerja

| # | Tingkat | Masalah | Perbaikan |
|---|---|---|---|
| 1 | Tinggi | "1.500" tersimpan sebagai 1,5 | Titik diikuti tiga angka = ribuan; berlaku juga di kolom uang kasbon, klaim, tarik gaji, persetujuan, dan gaji kandidat |
| 2 | Sedang | Mengubah arah KPI menyimpan angka tercatat lama, sehingga capaian salah | Angka tercatat dikosongkan |
| 3 | Sedang | Kalibrasi: isian hilang tanpa pesan bila anggota lain menyimpan lebih dulu | Isian dipertahankan, muncul pesan dan tombol "Muat versi terbaru" |
| 4 | Sedang | Notifikasi tidak dikirim lagi setelah perubahan bolak-balik | Kunci unik per pemberitahuan |
| 5 | Rendah | Batas 10 rekan bisa terlampaui | Persetujuan ulang dihitung terhadap batas |
| 6 | Rendah | Ubah target/check-in bisa masuk saat tahap siklus sedang dipindah | Keduanya memakai kunci siklus |
| 7 | Rendah | Atasan baru kadang tidak pernah diminta menilai | Penilaian atasan yang hilang dibuat kembali |
| 8 | Rendah | Notifikasi atasan lama tetap belum terbaca | Ditutup saat atasan berganti |
| 9 | Rendah | Mantan atasan masih bisa membaca target dan penilaian diri | Akses dicabut |
| 10 | Rendah | Tanggal riwayat memakai UTC | Memakai tanggal perusahaan (juga di halaman kandidat dan riwayat karyawan) |
| 11 | Rendah | Menambah banyak peserta bisa berhasil sebagian | Semua atau tidak sama sekali |
| 12 | Rendah | "Penilaian saya" memuat seluruh penugasan semua siklus | Satu kueri per penilai |

### Batch 3 — ATS, onboarding, persetujuan

| # | Tingkat | Masalah | Perbaikan |
|---|---|---|---|
| 1 | Tinggi | Menggabung kandidat membuang permintaan hapus data atau tarik persetujuan yang menunggu | Penggabungan ditolak selagi ada yang menunggu; riwayat permintaan ikut pindah |
| 2 | Sedang | Konversi tanpa penawaran diterima meninggalkan penawaran aktif | Penawaran yang belum dijawab ditarik |
| 3 | Sedang | Lamaran ditolak atau mundur, wawancara mendatang tetap terjadwal | Wawancara dibatalkan |
| 4 | Sedang | Nomor luar negeri berawalan 8 berubah menjadi 628… | Tanda `+` dipertahankan |
| 5 | Sedang | Tugas karyawan baru yang sudah keluar "terlambat" selamanya | Tidak muncul lagi di "tugas saya" dan laporan |
| 6 | Rendah | Notifikasi "Terlambat" tidak pernah ditandai terbaca | Ditutup saat selesai atau dialihkan |
| 7 | Rendah | Tugas yang dialihkan sering tidak memberi tahu pemilik baru | Selalu diberi tahu dan diingatkan lagi |
| 8 | Rendah | Halaman konversi menampilkan data karyawan tanpa izin lihat; NIK bisa dipakai menebak | Hanya "masih" atau "pernah" bekerja; NIK diabaikan tanpa izin data sensitif |
| 9 | Rendah | Dua penyelesaian bersamaan sama-sama tercatat | Hanya sekali |
| 10 | Rendah | Skor wawancara masih diterima setelah data kandidat dihapus | Ditolak |
| 11 | Rendah | Halaman dan daftar kandidat berbeda soal masa berlaku persetujuan | Memakai masa berlaku terlama |
| 12 | Rendah | Pengaju diminta menyetujui pengajuannya sendiri | Pengaju dan subjek tidak diminta; berlaku untuk semua jenis persetujuan |

### Batch 4 — Karyawan, organisasi, integrasi

| # | Tingkat | Masalah | Perbaikan |
|---|---|---|---|
| 1 | Tinggi | Impor melewati aturan karyawan yang belum mulai (`incoming`) | Aturan yang sama diterapkan |
| 2 | Sedang | Ganti nama departemen/jabatan memutus pengumuman, aturan pelatihan, dan siklus kinerja | Nama ikut diperbarui |
| 3 | Sedang | Ekspor CSV rentan rumus lewat `;` | Dijaga juga setelah `;`, tab, dan baris baru |
| 4 | Sedang | Draf tanda tangan bisa dibuang oleh orang di luar cabangnya | Ditolak |
| 5 | Rendah | Retensi bisa menghapus data karyawan yang direkrut kembali | Catatan keluar lama diabaikan |
| 6 | Rendah | Atasan karyawan yang belum mulai tidak bisa diatur dari bagan | Muncul sebagai "(Belum mulai)" |
| 7 | Rendah | Yang belum mulai diperlakukan sebagai karyawan aktif | Tanpa pengingat ulang tahun/kontrak; hapus tidak dikirim sebagai "PHK"; mulai lebih awal memajukan perjanjian |
| 8 | Rendah | Tujuan pembaca struk bisa diganti tanpa pernyataan baru | Wajib pernyataan ulang (juga di pengaturan tarik gaji) |
| 9 | Rendah | Jawaban layanan luar dimuat seluruhnya (tes: 64 MiB) | Dibaca paling banyak 256 KiB, batas 10 detik |
| 10 | Rendah | Balapan pengiriman data akuntansi | Waktu per percobaan; yang dibatalkan tidak berubah lagi |
| 11 | Rendah | Pesan galat API tidak menyebut status `INCOMING` | Ditambahkan, termasuk di OpenAPI |
| 12 | Rendah | Berkas yatim bila proses gagal | Berkas diambil kembali |

### Batch 5 — Absensi, jadwal, kiosk, fondasi

| # | Tingkat | Masalah | Perbaikan |
|---|---|---|---|
| 1 | Tinggi | Ketukan kedua di kiosk dalam hitungan detik mencatat pulang, lalu arah terbalik hari-hari berikutnya | Ketukan dalam 3 menit dianggap ketukan yang sama (juga untuk mesin absensi) |
| 2 | Rendah | Batas salah PIN kiosk terbagi antar perusahaan | Dipisah per perusahaan |
| 3 | Rendah | Connector membuang semua baris bila format jam memakai titik | Teks dibaca utuh; berkas yang gagal dibaca dicoba lagi |
| 4 | Rendah | Email notifikasi bisa terkirim dua kali | Tiap baris diklaim sebelum dikirim |
| 5 | Rendah | "Salin minggu sebelumnya" memakai lagi shift yang diarsipkan | Dilewati |
| 6 | Rendah | Isi ulang jadwal setelah jam shift berubah tidak berpengaruh | Jam baru dipakai |
| 7 | Rendah | Batas retensi memakai tanggal UTC | Memakai tanggal perusahaan |

### Batch 6 — LMS

| # | Tingkat | Masalah | Perbaikan |
|---|---|---|---|
| 1 | Sedang | Masa berlaku sertifikat yang pendek menugaskan ulang kursus keesokan harinya | Jarak perpanjangan dibatasi setengah masa berlaku |
| 2 | Sedang | Jam kuis basi setelah tombol Kembali peramban | Sisa waktu diminta ulang dari server |
| 3 | Sedang | Laporan gagal di atas 65.534 penugasan | Kueri dipecah per 10.000 |
| 4 | Rendah | Pembatalan berbalapan dengan penyelesaian (bisa terbit sertifikat) | Kunci bersama |
| 5 | Rendah | Ubah pelajaran memakai data lama, bisa mengembalikan berkas yang sudah diganti | Dibaca ulang setelah dikunci |
| 6 | Rendah | Jam kuis berhenti setelah gagal kirim | Jalan lagi dan mencoba ulang |
| 7 | Rendah | Waktu membaca PDF berhenti dihitung setelah 5 menit | Dihitung sampai 15 menit selama jendela fokus |
| 8 | Rendah | Ditugasi ulang tanpa notifikasi | Notifikasi dikirim |
| 9 | Rendah | Presentasi ODP bermakro diterima | Ditolak |
| 10 | Rendah | Karyawan keluar yang belum membuka kursus tampil "sedang berjalan" | Tampil belum mulai |
| 11 | Rendah | Kerja tugas harian terus membesar | Baris tanpa pekerjaan dilewati |

## 4. Keputusan Anda dan penerapannya

Tujuh hal yang tadinya menunggu keputusan sudah Anda putuskan dan diterapkan pada 2026-12-18. Catatan keputusannya ada di [keputusan-perburuan-bug](../superpowers/specs/2026-12-18-keputusan-perburuan-bug.md); laporan agen penerapnya di [hasil-7-keputusan](2026-12-17-bug-hunt/hasil-7-keputusan.md). Tiap keputusan ditulis tesnya lebih dulu dan terbukti gagal sebelum diperbaiki.

| # | Keputusan | Yang berubah | Perlu Anda ketahui |
|---|---|---|---|
| 1 | Batas kasbon **akumulatif** | Pokok yang belum lunas dari semua kasbon hidup (menunggu persetujuan, disetujui belum cair, aktif) ditambah pengajuan baru tidak boleh melewati batas, diperiksa saat mengajukan **dan** saat menyetujui. Peminjam melihat sisa limitnya ("Masih bisa dipinjam"), orang lain tidak. | Angka itu turunan dari gaji peminjam sendiri. Cicilan lewat payroll baru melepas ruang setelah periodenya diakui. Dua pengajuan menunggu yang bersama-sama melewati batas sama-sama ditolak sampai salah satunya ditolak. Kasbon yang sudah disetujui melebihi batas tetap bisa dicairkan. |
| 2 | Peringatan **"Buka penilaian"** | Dialog menyebut jumlah dan nama (maksimal 10, lalu "dan N lainnya") peserta yang targetnya belum disetujui, serta akibatnya: tidak ada nilai akhir. Membuka tetap boleh. | Tidak ada peringatan bila bobot target 0 (pernyataannya jadi tidak benar). Daftar mengikuti keadaan saat halaman dimuat. |
| 3 | **Kursi lowongan terbuka lagi** | Bila karyawan hasil konversi yang masih `incoming` dihapus atau diakhiri, `hired_count` berkurang satu kali; "Terpenuhi" kembali ke status sebelumnya. Berlaku untuk hapus, ubah lewat formulir, impor, API, dan pekerjaan harian. **Calon yang tidak datang setelah diaktifkan otomatis** (celah yang ditemukan agen penerap) ditutup dengan kotak centang **"Tidak pernah masuk kerja"** pada pemutusan dan pengunduran diri: dicentang HR, berlaku juga bagi yang sudah aktif, dan kursi dibuka saat perubahannya diterapkan (bukan saat diajukan). | Sistem tidak menebak dari absensi atau tanggal; bila HR lupa mencentang, kursi tetap terisi dan perlu dikoreksi. Penanda pada jenis perubahan lain diabaikan diam-diam. Data lama tidak disesuaikan. Yang berstatus `incoming` lalu nonaktif dulu baru diakhiri tidak tercakup. Laporan rekrutmen masih menghitungnya sebagai direkrut; tidak ada event integrasi saat kursi dibuka; kandidatnya tetap "diterima". Lowongan yang terpenuhi sebelum perubahan ini dibuka kembali sebagai "Dibuka", bukan "Ditahan". |
| 4 | Karyawan belum mulai boleh mengajukan perubahan data **termasuk rekening bank** | Perilaku tidak berubah (HR tetap menyetujui); dokumen arsitektur baris ~353 kini menyebut ini satu-satunya pengajuan yang boleh sebelum mulai. Satu tes mengunci (web dan API). | - |
| 5 | **Pindahkan peserta LMS** ke versi kursus terbaru | Tombol di halaman kursus dengan dialog konfirmasi (jumlah orang, mereka mulai dari awal, tenggat tetap). Hanya yang belum selesai di versi lama dan masih bekerja. Riwayat lama disimpan, kuis berjalan ditutup, tiap orang diberi tahu, tercatat di audit. Yang sudah selesai dan sertifikat tidak disentuh. | Pengguna LMS yang dibatasi cabang **ditolak seluruhnya** (403), karena hak mengelola LMS berlaku se-perusahaan. Yang dipindah tampil sebagai "putaran 2"; tautan ke halaman pendaftaran lama jadi 404. Tambahan percobaan kuis yang pernah diberikan di-reset. Tidak ada event integrasi `course_assigned`. Kursus yang diarsipkan tidak bisa dipindah. |
| 6 | Absen di luar jadwal: sesi yang dibuka **setelah satu sesi masuk-pulang lengkap** di hari kerja yang sama hanya ditutup ketukan otomatis hari itu | Ketukan hari berikutnya dihitung "masuk" baru; sesi lama menunggu tinjauan HR. Berlaku untuk kiosk otomatis dan mesin tanpa arah. Shift terjadwal, sesi pertama hari itu, dan arah eksplisit tidak berubah. | Panggilan darurat yang benar-benar selesai lewat tengah malam kini tampak sebagai kedatangan baru; HR mengoreksinya. Mesin yang datang di luar jam baru sampai ke tinjauan HR setelah 18 jam. |
| 7 | **"Salin minggu sebelumnya"** memakai jam shift terbaru | Susunan shift disalin, jamnya mengikuti jam shift sekarang; shift yang diarsipkan tetap dilewati. | Bila jam baru membuat dua shift terpisah bentrok, **seluruh salinan ditolak** untuk semua yang dipilih (pesan 422 berbahasa Indonesia) dan tidak ada yang tersalin. |

Data lama tidak disesuaikan oleh keputusan mana pun: kasbon yang sudah ada, lowongan yang sudah terpenuhi, dan jadwal yang sudah disalin tetap seperti semula.

**Sudah dikerjakan dengan asumsi, mohon dikonfirmasi:**

- Mengunci periode payroll yang belum berakhir hanya diperingatkan, tidak ditolak.
- Cuti berbayar tetap diterima di periode terkunci.
- Setelah cut-off diganti, satu periode bisa lebih pendek atau lebih panjang dari sebulan.
- Karyawan yang diskors atau keluar: kasbon yang belum disetujui dibatalkan. Yang sudah disetujui tetapi belum cair dibatalkan hanya bila keluar.
- Sesi tanpa absen pulang dihitung untuk lembur sampai akhir jendela dan ditandai.
- "1.500" berarti seribu lima ratus; satu setengah ditulis dengan koma.
- HR tanpa izin lihat karyawan hanya diberi tahu kandidat masih atau pernah bekerja.
- Direkrut kembali lalu dikeluarkan lewat ubah data langsung: tanggal keluar dianggap tidak diketahui, tidak ada yang dihapus.
- Kiriman akuntansi yang sudah dibatalkan tetapi diterima penerima tetap dicatat diterima.
- Jarak perpanjangan sertifikat paling banyak 15 hari per bulan masa berlaku. Kursus lama yang melewati batas tidak bisa menyimpan pengaturan sampai angkanya diturunkan.
- Orang yang ditugasi ulang padahal sudah menyelesaikan semua materi langsung dinyatakan selesai.
- Absen kiosk "arah otomatis" dalam 3 menit tidak mencatat apa pun. Yang benar-benar pulang secepat itu memakai mode pilih arah.

## 5. Perubahan API dan perilaku yang terlihat dari luar

- API impor karyawan kini menolak baris yang melanggar aturan `incoming`.
- API pengakuan akuntansi menjawab 409 `duplicate_acknowledgement` bila totalnya berbeda.
- API kiosk tanpa `direction` dalam 3 menit menjawab 201 dengan absen sebelumnya. Aplikasi kiosk yang terpasang tidak perlu diubah.
- Lembur dan cuti tanpa gaji di periode terkunci kini dijawab 422 dengan pesan Indonesia. Aplikasi ESS menampilkannya apa adanya.
- Ekspor CSV: sel berisi tab lalu `=` kini diberi tanda pengaman.

- Rute baru `POST /lms/courses/{course}/version-moves` (memindahkan peserta ke versi terbaru); tidak ada event integrasi `course_assigned` untuk pemindahan.
- "Salin minggu sebelumnya" bisa menjawab 422 bila jam shift terbaru membuat jadwal bentrok.
- Perubahan kepegawaian jenis pemutusan dan pengunduran diri menerima field opsional `never_started` (web dan API, ada di OpenAPI) dan menampilkannya di respons; jenis lain mengabaikannya.
- Pengajuan kasbon dan persetujuannya bisa ditolak karena batas akumulatif; halaman kasbon membawa properti `available` (sisa yang boleh dipinjam, hanya untuk peminjam).

Tidak ada kode aplikasi mobile yang diubah.

## 6. Batas pembuktian dan yang belum diperiksa

**Pembuktian yang lebih lemah:**

- Batch 1 #2: perbaikan ditulis sebelum tes terlihat gagal; diuji dengan mematikan pengaman (4 tes gagal).
- Batch 1 #7: diuji di tingkat repository, bukan balapan sungguhan.
- Batch 2 #12: tes tidak mungkin gagal sebelumnya karena kuerinya baru; kecepatan tidak diukur.
- Batch 3 #8: tes layar ditulis setelah perubahan.
- Batch 4 #10: kunci anti-tumpang-tindih tidak punya tes. #9: satu tes waktu ditulis bersama perbaikannya.
- Batch 6 #2, #6, #7: hanya di lingkungan tes, belum di peramban. #9 belum dicoba dengan berkas LibreOffice asli.
- Alat tes memakai satu koneksi per database, sehingga balapan disimulasikan, bukan dijalankan sungguh-sungguh bersamaan.

**Belum diperiksa oleh pencari bug:**

- **Tidak ada uji peramban** untuk satu pun temuan.
- Sebagian besar halaman dan komponen frontend cuti, lembur, klaim, payroll, karyawan, dan rekrutmen tidak dibaca.
- Rumus PPh 21, BPJS, THR, dan pengali lembur tidak dihitung ulang.
- Modul tarik gaji (selain pemakaiannya oleh payroll), rekonsiliasi akuntansi, dan pembaca struk OCR.
- Aplikasi mobile, kecuali bagian yang bersentuhan dengan absen kiosk dan teks galat.
- Uji beban. Membuka penilaian kinerja atau menerbitkan kursus untuk ribuan orang berpotensi melewati batas waktu 30 detik.
- Ganti nama **cabang** dari platform tidak punya pemberitahuan ke HRMS, sehingga aturan pelatihan yang menyebut cabang masih bisa terlepas.

Jadi laporan ini tidak berarti HRMS bebas bug.

**Celah fitur yang sudah diketahui sebelum perburuan** (bukan bug): sertifikat tidak bisa dicabut atau diterbitkan ulang; hasil penilaian dan sertifikat belum dipakai modul lain; belum ada dasbor analitik, grafik, atau layar mobile untuk kinerja dan LMS; aturan LMS belum per grade; persetujuannya belum memakai mesin persetujuan bersama; PDF sertifikat hanya Latin-1; berkas pelajaran tidak dienkripsi; teks persetujuan kandidat perlu ditinjau ahli hukum.

## 7. Verifikasi akhir

Setiap batch saya uji ulang sendiri pada modul yang disentuh sebelum batch berikutnya dimulai. Setelah batch 6, tes penuh dijalankan sekali:

| Perintah | Hasil |
|---|---|
| `cargo test --workspace --no-fail-fast` | **1502 lulus, 0 gagal** (1492 aplikasi, 10 connector) |
| `npm test` | **581 lulus, 0 gagal** (44 berkas) |
| `cargo clippy --all-targets --workspace` | bersih |
| `cargo fmt --all --check` | bersih |
| `npm run types:check`, `npm run check`, `npm run build` | lulus |

Dibanding sebelum perburuan, tes Rust bertambah 100 dan tes frontend bertambah 16. Satu peringatan linker macOS (`__eh_frame section too large`) muncul saat membangun biner tes; tidak memengaruhi hasil.

Database dan role tes sudah bersih dan sama dengan keadaan awal. Satu role `..._aitools` milik proyek lain dibiarkan.

### Verifikasi tujuh keputusan (2026-12-18)

Atas instruksi Anda, tes tidak dijalankan penuh; hanya domain dan berkas yang disentuh.

| Perintah | Hasil |
|---|---|
| `cargo test --lib` untuk `cash_advance`, `attendance`, `ats`, `employees`, `lms`, `performance`, `testing`, `shared::tenancy` | **1021 lulus, 0 gagal** (dijalankan sendiri; agen penerap mencatat 945 untuk himpunan yang sedikit lebih sempit) |
| `vitest related` untuk 12 berkas frontend yang diubah | 6 berkas, 109 tes lulus |
| `architecture.test.ts` + `tour.test.ts` | 113 lulus |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | bersih |
| `npm run types:check`, `npm run check`, `npm run build` | lulus |

Tenant dev: 97 migrasi menjadi 99; kolom `ats_conversions.seat_returned_at`, `ats_requisitions.filled_while_held`, dan `lms_enrollments.moved_to_id` ada (tenant dev tidak punya konversi, lowongan, atau pendaftaran, jadi tidak ada baris yang terdampak). Database tes sama dengan keadaan awal; satu role `..._aitools` milik proyek lain dibiarkan. Belum ada uji peramban, dan Flutter tidak diuji karena tidak ada kode mobile yang berubah.

### Penutupan celah "calon tidak datang" (2026-12-18)

| Perintah | Hasil |
|---|---|
| `cargo test --lib` untuk `employees`, `ats`, `testing`, `shared::tenancy` | **684 lulus, 0 gagal** (dijalankan sendiri) |
| `vitest related` untuk berkas frontend yang diubah | 2 berkas, 102 tes lulus |
| `architecture.test.ts` + `tour.test.ts` | 113 lulus |
| clippy (workspace), fmt, types:check, check, build | bersih |

Tenant dev: 99 migrasi menjadi 100; kolom `employment_changes.never_started` (boolean, default false) ada. Database dan storage tes sama dengan keadaan awal (selain role `..._aitools` milik proyek lain). Belum ada uji peramban. Satu catatan jujur: agen tidak mendapat bukti "tes merah" untuk tes Rust sebelum implementasi karena mesin membeku; penggantinya, pemicunya dicabut sementara dan tiga tes ATS gagal seperti seharusnya (`t-rust-mutation.log`), lalu dipulihkan.

Selama pengujian ini mesin tidak membeku. Kompilasi dibatasi 3 proses paralel dan dijalankan satu per satu; swap sempat mencapai sekitar 8 GB (memori bebas terendah 28%), sebagian besar akibat aplikasi lain, bukan Rust.
