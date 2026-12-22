# Rancangan Task 009 — Performance Management dan LMS

Tanggal: 2026-12-17. Sumber: `docs/TASKS/09_Kinerja_dan_LMS_009/README.md`, PRD PM-01 s.d. PM-04 dan LMS-01 s.d. LMS-03, `Domain_Modular_Architecture.md`. Acuan produk: Mekari Talenta.

Pengguna meminta Task 009 diselesaikan tanpa ditunggui; keputusan produk di bawah diambil dengan acuan Talenta dan menunggu koreksi. Tidak ada satu pun yang sudah disetujui pengguna secara terpisah.

## 1. Maksud

Target, check-in, penilaian, dan tindak lanjut tercatat sepanjang periode, bukan hanya formulir di akhir tahun; L&D bisa membuktikan siapa sudah menyelesaikan SOP atau orientasi, termasuk di cabang jauh; keputusan bonus atau promosi bisa dirunut ke hasil yang sudah disetujui.

## 2. Tujuan, bukan-tujuan, anti-tujuan

**Tujuan.** Seluruh isi PM-01 s.d. PM-04, LMS-01 s.d. LMS-03, enam logika bisnis dan laporan di README Task 009.

**Bukan-tujuan.** Layar di aplikasi mobile ESS; SCORM/xAPI; kelas langsung dan jadwal ruang; ringkasan AI; penulisan langsung ke payroll; halaman verifikasi sertifikat tanpa login.

**Anti-tujuan.** Manajer atau admin bisa mengetahui siapa menulis penilaian 360 anonim; bobot target bukan 100% lolos; karyawan melihat hasil sebelum siklus diterbitkan; kunci jawaban kuis sampai ke peramban sebelum dikumpulkan; hasil kalibrasi berubah tanpa alasan tercatat.

## 3. Pendekatan

1. **Dua domain, `performance` dan `lms`** (sudah ada kerangkanya di arsitektur), berfase. *Dipilih:* pemiliknya berbeda (HRBP dan L&D) dan tidak berbagi tabel.
2. Satu domain "talent". Ditolak: melanggar dokumen arsitektur tanpa manfaat.
3. Penilaian 360 memakai domain `approvals`. Ditolak: penilaian bukan persetujuan; anonimitas tidak bisa dijamin di riwayat persetujuan.

## 4. Kinerja (`performance`)

**Siklus.** `draft → goal_setting → in_progress → review → calibration → published → closed`. Pengaturan per siklus dibekukan saat dibuka: bobot KPI vs kompetensi (bawaan 70/30), skala 1–5 berlabel, bobot per hubungan penilai (bawaan atasan 50, diri 10, rekan 25, bawahan 15), ambang anonimitas (bawaan 3, minimum 3), batas capaian (bawaan 120%). Peserta: karyawan aktif seluruh perusahaan atau per departemen/cabang, bergabung sebelum batas yang ditetapkan.

**Target.** KPI (maximize, minimize, binary; target, satuan, bobot) dan OKR (objective berbobot dengan key result terukur). Tingkat perusahaan, departemen, individu, dengan penautan ke induk. Total bobot individu harus 100% untuk diajukan; atasan menyetujui atau mengembalikan dengan catatan; perubahan sesudah disetujui diajukan ulang. Check-in berisi angka, catatan, dan bukti berkas; pengingat sesuai irama (mingguan, dua mingguan, bulanan).

**Rumus** (dengan vektor tes): maximize `aktual/target`; minimize `target/aktual`, aktual 0 bernilai batas atas; binary 0 atau 100; dibatasi batas capaian; skor KPI adalah rata-rata berbobot, dipetakan ke skala 1–5.

**Kompetensi.** Pustaka kompetensi dengan rubrik per tingkat; set kompetensi per siklus, boleh berbeda per departemen atau jabatan.

**360.** Penilai: diri, atasan (dari struktur organisasi), bawahan langsung, rekan (diusulkan karyawan, disetujui atasan). **Anonimitas dibangun di data, bukan di layar:** draf tersimpan bersama penugasan; saat dikirim, jawaban rekan dan bawahan dipindahkan ke tabel tanpa id penilai, tanpa id penugasan, dan tanpa waktu sama sekali (lihat "Fase P2: yang dibangun"), lalu draf dihapus. Audit dan outbox hanya mencatat bahwa seseorang sudah mengirim. Konsekuensinya jawaban anonim tidak bisa diubah sesudah dikirim, dan UI menyatakannya. Kelompok di bawah ambang tidak ditampilkan; rekan dan bawahan digabung bila gabungannya mencapai ambang, selain itu dikeluarkan dan bobotnya dibagi ulang. Komentar ditampilkan teracak. Daftar penilai tidak boleh dikurangi setelah review dibuka sehingga kelompok menjadi bisa ditebak.

**1-on-1, umpan balik, kudos.** Pertemuan atasan–bawahan dengan agenda, catatan bersama, catatan pribadi atasan, dan action item (pemilik, tenggat, status). Umpan balik berkelas privasi: hanya penerima; penerima dan atasannya; kudos publik se-perusahaan.

**Kalibrasi dan 9-box.** Komite per siklus dengan cakupan departemen; skor mentah dan skor terkalibrasi disimpan terpisah; setiap perubahan wajib alasan dan masuk audit; anggota tidak mengkalibrasi dirinya. Sumbu X skor kinerja akhir (tiga pita), sumbu Y potensi yang dinilai atasan (rendah/sedang/tinggi) didampingi skor kompetensi. Distribusi per departemen ditampilkan sebagai pembanding, tanpa paksaan kurva.

**Terbit dan serah terima.** Karyawan melihat skor akhir dan ringkasan hanya setelah `published`, lalu mengakui sudah membaca (boleh menyertakan tanggapan). Domain `performance` menyediakan antarmuka publik hasil-disetujui (id siklus, karyawan, skor, kuadran, versi) untuk bonus atau promosi; tidak menulis ke payroll.

## 5. Pembelajaran (`lms`)

**Kursus.** Kursus → bab → materi: video MP4, PDF, presentasi, tautan luar, teks. Draf lalu terbit sebagai versi; peserta terikat pada versi saat ditugaskan. Berkas hanya lewat aplikasi (tidak ada URL publik), jenis diperiksa dari isi, ukuran dibatasi dan batasnya ditampilkan.

**Penugasan.** Manual, atau aturan otomatis per departemen, cabang, jabatan, dan karyawan baru (orientasi). Kursus wajib punya tenggat relatif; job harian menugaskan yang baru memenuhi aturan, mengingatkan, dan menaikkan yang terlambat ke atasan dan L&D.

**Kuis.** Bank soal pilihan ganda dan benar/salah; acak; batas waktu ditegakkan server; nilai lulus; batas percobaan; kunci jawaban tidak pernah dikirim sebelum jawaban terkumpul.

**Sertifikat.** PDF dengan nomor seri unik saat lulus; masa berlaku; penugasan ulang otomatis sebelum kedaluwarsa; pencarian nomor seri di dalam aplikasi.

**Kemajuan.** Per materi: selesai dan durasi belajar (dihitung dari denyut saat halaman terbuka, dibatasi agar tab menganggur tidak menambah).

## 6. Akses

| Izin atau hubungan | Boleh |
|---|---|
| `performance.manage` (HR) | siklus, kompetensi, peserta, komite, terbit, laporan seluruh perusahaan |
| anggota komite siklus | kalibrasi dalam cakupannya |
| atasan (struktur organisasi) | target, check-in, penilaian, dan laporan timnya sendiri |
| karyawan | miliknya sendiri; kudos |
| `lms.manage` (L&D) | kursus, soal, penugasan, laporan pembelajaran |

Izin baru diberikan ke peran `hr_manager`; `performance.manage` dan `lms.manage` berlaku seluruh perusahaan.

## 7. Laporan

Penyelesaian target dan review, distribusi skor dan selisih antar penilai-atasan, tingkat respons 360, umur action item, 9-box, penyelesaian kursus, nilai kuis, durasi belajar per karyawan dan divisi, sertifikat yang akan kedaluwarsa. CSV aman; manajer hanya timnya.

## 8. Fase

| Fase | Isi |
|---|---|
| P1 | siklus, peserta, kompetensi, target, persetujuan target, check-in |
| P2 | penilaian diri, atasan, 360 anonim, perhitungan skor |
| P3 | 1-on-1, action item, umpan balik, kudos |
| P4 | kalibrasi, 9-box, terbit, hasil-disetujui, laporan kinerja |
| L1 | kursus, materi, versi, penugasan manual dan aturan, kemajuan |
| L2 | kuis, sertifikat, kedaluwarsa, eskalasi, laporan pembelajaran |

Tiap fase diverifikasi sebelum fase berikutnya.

## 9. Pengujian

Perintah pengguna 2026-12-16: tidak ada full test suite; hanya tes untuk berkas yang diubah. Akibatnya butir checklist README yang meminta `cargo test` dan `npm test` penuh tidak bisa dicentang tanpa izin baru. Clippy, format, typecheck, lint, build, dan uji peramban tetap dijalankan tiap fase.

## Fase P1: yang dibangun (2026-12-17)

Menu **Kinerja**: **Siklus kinerja** (`/performance/cycles`, `/performance/cycles/{cycle}`) dan **Kompetensi** (`/performance/competencies`) untuk `performance.manage`; **Target saya** (`/performance/my-goals`) dan **Target tim** (`/performance/team-goals`) untuk yang punya `self.view`. Job `performance:reminders` berjalan 07.30 WIB.

### Cara memakai

- **HR:** tulis kompetensi beserta arti lima tingkatnya; buat draf siklus (periode, batas tanggal masuk, cakupan, frekuensi check-in, bobot); di halaman siklus pilih kompetensi dan tulis target perusahaan atau departemen; tekan **Buka penyusunan target**; setelah target disetujui tekan **Mulai masa berjalan**.
- **Karyawan:** di Target saya tambahkan KPI atau OKR sampai jumlah bobot 100, kirim ke atasan, lalu selama masa berjalan isi check-in (angka, catatan, bukti).
- **Atasan:** di Target tim buka nama bawahan, setujui atau kembalikan dengan catatan.

### Keputusan produk (bisa dikoreksi)

- Persetujuan berlaku atas seluruh set target. Perubahan apa pun sesudah dikirim atau disetujui mengembalikannya ke draf.
- Check-in dibuka bila siklus berjalan dan set pernah disetujui sekali; set yang sedang diubah tidak menghentikan check-in. Yang mengisi hanya pemilik target atau `performance.manage`, bukan atasan.
- Target perusahaan, departemen, beserta check-in-nya hanya ditulis `performance.manage`. Target individu ditulis pemiliknya atau `performance.manage`; disetujui atasan atau `performance.manage`, tidak pernah oleh pemiliknya.
- Target angka harus lebih dari 0. Ukuran yang belum diisi bercapaian 0, juga untuk "makin kecil makin baik". Capaian OKR adalah rata-rata hasil kuncinya dengan bobot sama.
- Sesudah draf, hanya nama, tanggal selesai, dan frekuensi check-in yang bisa diubah. Kompetensi dan peserta bisa diubah sampai penilaian dibuka. Siklus menyimpan salinan kompetensi, disegarkan sekali saat dibuka.
- "Setiap bulan" berarti 30 hari.
- Peserta: bekerja saat ini (bukan sudah keluar atau `incoming`) dan masuk paling lambat pada batas tanggal; yang tanggal masuknya tidak diketahui diikutkan. Akun yang disuspend tetap peserta tetapi tidak diingatkan.
- Departemen, jabatan, dan cabang peserta disalin saat ditambahkan. Atasannya mengikuti garis atasan utama hari itu sampai hasil terbit; delegasi persetujuan tidak dipakai untuk target.
- Peserta yang sudah punya target tidak bisa dikeluarkan.
- Bukti: PDF, PNG, atau JPEG sampai 5 MB, disimpan terenkripsi, setiap unduhan masuk audit. Catatan check-in dan persetujuan terenkripsi.

### Yang dipakai fase berikutnya

Semua diekspor dari `src/domains/performance/mod.rs`.

- `CycleStatus` (`next()`, `takes_goals()`) dan `manage_cycles::advance`, hanya satu langkah maju. P2 memperluas `AdvancementForm` (`delivery/http/requests.rs`) dan `nextStep` (`schemas/performance.ts`), yang sekarang berhenti di `in_progress`.
- `Cycle.details.settings: CycleSettings` (`kpi_weight`, `competency_weight`, `scale_labels`, `relation_weights`, `anonymity_threshold`, `achievement_cap`).
- Tabel `performance_participants` (`cycle_id`, `employee_id`, `manager_employee_id`, salinan departemen/jabatan/cabang, status set target); `manage_participants::current` dan `current_one` memberi peserta dengan atasan hari ini.
- `policies::kpi_achievement(direction, target, actual, cap)`, `policies::weighted_score(&[(weight, achievement)])`, `policies::scale_score(achievement, cap)` (0% = 1, batas = 5), `policies::competencies_for(department, position, &chosen)`; angka memakai `Decimal` empat desimal.
- `manage_goals::progress(cycle, goals)` untuk capaian berbobot satu orang.

### Belum dibangun

Penilaian, skor akhir, dan tahap sesudah `in_progress` (P2 dan P4); delegasi persetujuan target; aplikasi mobile.

## Fase P2: yang dibangun (2026-12-17)

Menu **Kinerja** bertambah **Penilaian saya** (`/performance/my-reviews`, formulir di `/performance/my-reviews/{assignment}`) dan **Rekan penilai** (`/performance/peer-proposals`) untuk `self.view`. Halaman siklus mendapat tombol **Buka penilaian** dan **Tutup penilaian** serta halaman **Kelengkapan / Hasil penilaian** (`/performance/cycles/{cycle}/results`, `performance.manage`). Tahap yang bisa dicapai kini sampai `calibration`. Migrasi: `2026_12_17_210000_create_performance_reviews`.

### Cara memakai

- **Karyawan:** selama penyusunan target dan masa berjalan, usulkan rekan di Rekan penilai (paling banyak 10).
- **Atasan:** setujui atau tolak usulan di halaman yang sama (HR juga boleh, tidak pernah untuk dirinya sendiri).
- **HR:** tekan **Buka penilaian**. Setiap peserta yang masih bekerja dinilai oleh dirinya, atasannya hari itu, bawahan langsungnya, dan rekan yang disetujui; hubungan berbobot 0 tidak diminta. Ditolak bila bobot kompetensi lebih dari 0 dan ada peserta tanpa kompetensi.
- **Penilai:** di Penilaian saya beri nilai 1-5 per kompetensi (komentar opsional), simpan draf atau kirim. Yang terkirim tidak bisa diubah.
- **HR:** pantau jumlah yang sudah mengirim; tekan **Tutup penilaian**; sesudahnya skor dan rincian per orang tampil.

### Perhitungan skor

- Nilai kelompok adalah rata-rata semua nilai dalam kelompok itu. Skor kompetensi adalah rata-rata berbobot kelompok yang boleh tampil; bobot kelompok yang tidak tampil dibagi ulang. Kosong bila tidak ada kelompok selain penilaian diri.
- Skor target = `scale_score(progress, cap)`, hanya bila set target disetujui dan tidak kosong. Target yang belum disetujui saat penilaian dibuka tidak ikut.
- Skor akhir = bobot KPI x skor target + bobot kompetensi x skor kompetensi. Bila bagian berbobot tidak ada, skor akhir kosong (ditangani di kalibrasi, P4).
- Skor tidak disimpan; dihitung dari jawaban yang sudah tertutup (peserta, kompetensi, bobot, target, dan penilai sudah beku).

### Anonimitas: bagaimana ditegakkan

- Tabel `performance_anonymous_responses` berisi `id, tenant_id, cycle_id, subject_employee_id, relation, answers` saja: tanpa id penilai, id penugasan, waktu, atau tanggal (lebih ketat daripada "tanggal saja"). `id` adalah UUID versi 4 (acak), bukan nomor urut dan bukan UUIDv7.
- Setiap kiriman menulis ulang **semua** baris anonim orang itu dengan kunci baru dan sandi baru dalam satu transaksi, sehingga tidak ada baris yang lebih tua dari yang lain.
- Jawaban dienkripsi. Draf dikosongkan saat dikirim (dan semua draf yang tak terkirim saat penilaian ditutup). Draf hanya dikembalikan ke akun yang menulisnya, sehingga menunjuk data karyawan penilai ke akun lain tidak membuka drafnya.
- Audit dan outbox untuk kiriman rekan/bawahan: tanpa pelaku, hanya `cycle_id`. Draf tidak diaudit.
- Isian penilaian (`answers`, `summary`) tidak pernah disimpan ke sesi saat ditolak validasi.
- **Selama penilaian berjalan tidak ada skor atau komentar anonim yang ditampilkan kepada siapa pun**, HR juga: melihat sebelum dan sesudah satu kiriman akan membuka jawaban orang itu. Yang tampil hanya jumlah yang sudah mengirim, tanpa nama. Ini menggantikan "hasil sementara" pada rencana.
- Sesudah ditutup: rekan dan bawahan tampil sendiri-sendiri hanya bila setiap kelompok yang ada isinya mencapai ambang; bila tidak, digabung ("Rekan dan bawahan") hanya bila keduanya ada isinya dan jumlahnya mencapai ambang; selain itu dikeluarkan. Gabungan tidak pernah tampil bersama salah satu bagiannya, dan skor akhir hanya dibuat dari yang tampil, jadi kelompok tersembunyi tidak bisa diperoleh dengan pengurangan (diuji untuk semua pasangan 0-9).
- Komentar tampil terurut abjad per kompetensi, sehingga urutannya tidak berkaitan dengan siapa atau kapan.
- Daftar penilai tetap sejak dibuka: usulan terkunci, penilai tidak dikurangi. Hanya penilaian atasan yang belum dikirim berpindah ke atasan baru (tanpa membawa draf atasan lama).

### Batas anonimitas (jujur)

Anonimitas berlaku terhadap pengguna aplikasi, termasuk HR dan admin tenant. **Tidak** berlaku terhadap orang yang menguasai server atau basis data:

- Administrator basis data yang punya WAL, replikasi logis, atau cadangan dari beberapa titik waktu, ditambah `APP_KEY`, bisa membandingkan isi sebelum dan sesudah satu kiriman dan tahu jawaban siapa yang baru masuk, karena penugasan ditandai terkirim dalam transaksi yang sama.
- Versi baris lama (draf yang terkait penilai, dan set baris anonim sebelumnya) tetap ada di berkas basis data sampai `VACUUM`.
- `xmin` menunjukkan siapa pengirim terakhir untuk seseorang (bukan baris mana miliknya).
- Log akses server, tabel sesi pusat (URL dan waktu terakhir), dan waktu baca notifikasi penilai menunjukkan **kapan** seseorang mengirim, bukan isinya.

Terhadap pengguna aplikasi masih ada yang bisa disimpulkan dan tidak bisa dicegah oleh data:

- Penilai tahu jawabannya sendiri: HR atau atasan yang juga penilai dalam kelompok bisa menguranginya dari rata-rata. Penilai yang bersekongkol bisa melakukan hal yang sama (pada ambang 3, dua orang cukup).
- Rata-rata ekstrem (misalnya 5,0) berarti semua menjawab sama; gaya bahasa komentar bisa dikenali, apalagi di tim kecil.
- Atasan dan HR menyetujui daftar rekan, dan garis atasan menentukan bawahan; keduanya bisa dipakai membentuk kelompok sebelum penilaian dibuka (perubahannya diaudit).
- Jumlah pengirim menunjukkan ikut tidaknya seseorang bila kelompoknya hanya satu orang.
- Bila atasan baru di tengah penilaian sebelumnya juga rekan yang dinilai, ia tetap dihitung di kelompok dan tahu jawabannya sendiri.

### Keputusan produk (bisa dikoreksi)

- Usulan rekan hanya saat `goal_setting` dan `in_progress`. Rekan harus bekerja dan punya akun, bukan diri sendiri, atasan, atau bawahan.
- Satu penilai satu hubungan saat dibuka. Yang keluar atau belum mulai tidak dinilai dan tidak menilai. Atasan atau bawahan tanpa akun tetap tercatat diminta, tetapi tidak bisa mengisi.
- HR tidak melihat hasilnya sendiri. Karyawan dan atasan belum melihat hasil apa pun di P2 (atasan hanya melihat penilaian diri bawahan yang sudah terkirim dan capaian targetnya di formulirnya).
- Pengingat penilaian mengikuti irama siklus sejak penilaian dibuka, tanpa menyebut nama yang dinilai; usulan rekan yang menunggu juga diingatkan ke atasan.

### Yang dipakai fase berikutnya

- `score_reviews::computed(ports, tenant, cycle) -> Result<Vec<Score>, ReviewRefusal>` (`Score { employee_id, kpi, competency, final_score, groups }`), `NotYet` sebelum `calibration`; pemanggil yang memutuskan siapa boleh melihat. `score_reviews::results` dan `sheet` sudah memeriksa akses HR.
- `policies::final_score`, `combine_groups`, `competency_score`; `CycleStatus::{takes_reviews, reviews_closed}`; `run_reviews::completion` (jumlah kiriman per orang, untuk laporan tingkat respons).
- P4 memperluas `AdvancementForm` dan `nextStep`, yang sekarang berhenti di `calibration`.

### Belum dibangun

Kalibrasi, terbit, hasil untuk karyawan dan atasan, laporan dan CSV (P4); mengingatkan manual; penilaian di aplikasi mobile.

## Fase P3: yang dibangun (2026-12-17)

Menu **Kinerja** bertambah **1-on-1** (`/performance/one-on-ones`, halaman pertemuan di `/performance/one-on-ones/{meeting}`), **Umpan balik** (`/performance/feedback`), dan **Dinding kudos** (`/performance/kudos`) untuk `self.view`. Tidak terikat siklus. Migrasi: `2026_12_17_220000_create_performance_conversations` (`performance_meetings`, `performance_private_notes`, `performance_action_items`, `performance_feedback`).

### Cara memakai

- **1-on-1:** atasan atau bawahan langsungnya menjadwalkan pertemuan (tanggal, jam opsional, agenda). Keduanya menulis agenda dan catatan bersama, menambah action item (pemilik salah satu dari mereka, tenggat), menandai selesai, dibatalkan, atau dibuka lagi, dan menandai pertemuan sudah berlangsung atau dibatalkan. Atasan juga punya catatan pribadi.
- **Umpan balik:** pilih orang, pilih siapa yang boleh membaca (hanya penerima; penerima dan atasannya; kudos untuk semua), tulis, kirim. Daftarnya per tab: Diterima, Terkirim, dan Tim saya (hanya bila punya bawahan).
- **Dinding kudos:** semua kudos perusahaan, terbaru di atas.

### Privasi: bagaimana ditegakkan

- Pertemuan, catatan, dan action item hanya diberikan bila data karyawan **dan** akun cocok dengan salah satu dari dua orang yang tercatat saat pertemuan dibuat. Selain itu jawabannya 404, termasuk untuk HR, pemegang izin apa pun, dan atasan berikutnya.
- Catatan pribadi atasan ada di tabel terpisah, disandikan, dan dicari menurut akun penulisnya. Halaman bawahan selalu menerima `null`; bawahan yang mencoba menulisnya mendapat 404.
- Agenda, catatan bersama, catatan pribadi, judul action item, dan isi umpan balik disandikan. Teksnya tidak masuk audit, outbox, lonceng, atau isian lama di sesi (`dont_flash`). Lonceng hanya menyebut nama dan tanggal.
- Umpan balik: kueri tiap tab sudah menyaring, lalu `policies::may_read` diterapkan sekali lagi ke tiap baris. "Hanya penerima" terikat ke akun penerima saat ditulis.
- Audit dan outbox umpan balik hanya memuat nomor umpan balik dan kelasnya, tidak isi atau penerimanya.

### Pergantian atasan

- Atasan baru **tidak** melihat apa pun dari pertemuan atasan lama: pertemuan, agenda, catatan bersama, catatan pribadi, dan action item.
- Yang ia lihat: umpan balik kelas "penerima dan atasannya" untuk bawahannya, termasuk yang ditulis sebelum ia menjadi atasan. Atasan lama kehilangan akses itu. "Hanya penerima" tidak pernah terlihat.
- Pasangan lama tetap membaca pertemuan mereka. Agenda dan catatan bersama tidak bisa diubah, action item tidak bisa ditambah atau diubah; status action item dan status pertemuan tetap bisa diubah, dan atasan lama masih bisa menyimpan catatan pribadinya.

### Keputusan produk (bisa dikoreksi)

- Atasan maupun bawahan boleh menjadwalkan. Pasangan mengikuti garis atasan utama hari itu; delegasi tidak dipakai.
- Agenda dan catatan bersama memakai nomor revisi: simpanan dari halaman yang sudah basi ditolak, tidak menimpa.
- Pengingat action item (lewat `performance:reminders`, juga tanpa siklus berjalan): sehari sebelum atau pada hari tenggat satu lonceng, lalu satu per minggu selama terlambat, hanya ke pemiliknya. Berhenti bila selesai atau dibatalkan; membatalkan pertemuan tidak membatalkan action item-nya. Pertemuan sendiri tidak punya pengingat.
- Penulis boleh menghapus tulisannya; HR (`performance.manage`) hanya boleh menghapus kudos. Umpan balik tidak bisa diubah.
- Karyawan yang keluar, belum mulai, tanpa akun, atau akunnya disuspend tidak bisa dipilih sebagai penerima.

### Batas privasi (jujur)

- HR yang boleh mengubah garis atasan bisa menjadikan dirinya (atau orang lain) atasan seseorang, atau menautkan akun lain ke data karyawan atasannya, lalu membaca umpan balik kelas "penerima dan atasannya". Perubahannya diaudit. Cara ini tidak membuka pertemuan, catatan pribadi, atau "hanya penerima", karena ketiganya terikat ke akun.
- Siapa pun yang bisa masuk sebagai suatu akun (misalnya admin SSO yang mengatur ulang sandinya) membaca apa yang dibaca akun itu.
- Administrator server atau basis data yang memegang `APP_KEY` bisa membaca semuanya.
- Audit menunjukkan bahwa seseorang menjadwalkan, menulis, atau mengirim sesuatu dan kapan, tanpa isinya.
- Bila akun penerima diganti, umpan balik lama "hanya penerima" tidak tampil di akun baru.

### Yang dipakai fase berikutnya

- `manage_action_items::ages(ports, TenantScope) -> Vec<ActionAge { owner_employee_id, status, created_on, due_on, done_on }>` untuk laporan umur action item (P4): semua action item tenant, termasuk dari pertemuan yang dibatalkan, tanpa teks. Pemanggil yang memutuskan siapa boleh melihat (manajer hanya timnya hari itu).

### Belum dibangun

Layar aplikasi mobile; pengingat pertemuan; mengubah umpan balik terkirim; pencarian selain pemilih penerima; daftar pertemuan belum berhalaman; laporan (P4).

## Fase P4: yang dibangun (2026-12-17)

Menu **Kinerja** bertambah **Hasil saya** (`/performance/my-result`), **Kalibrasi** (`/performance/calibration`), **9-box** (`/performance/nine-box`), dan **Laporan kinerja** (`/performance/reports`) untuk `self.view`; isi tiap halaman ditentukan hubungan orangnya. Halaman siklus bertambah kartu **Komite kalibrasi**, halaman target tim bertambah kartu **Potensi bawahan**, dan halaman hasil penilaian HR menampilkan skor mentah, riwayat, dan pengakuan. Migrasi: `2026_12_17_230000_create_performance_calibration` (`performance_results`, `performance_calibrations`, `performance_committee_members`; `performance_participants` bertambah `potential`, `potential_by_sub`).

### Cara memakai

- **HR:** tambah anggota komite di halaman siklus (semua departemen atau yang dipilih). Tutup penilaian: angka tiap peserta disimpan dan komite diberi tahu. Sesudah komite selesai, tekan **Terbitkan hasil**, lalu **Tutup siklus**. Tanpa komite, hasil terbit sama dengan skor terhitung.
- **Atasan:** selama penilaian dibuka, isi potensi tiap bawahan (rendah, sedang, tinggi). Sesudah terbit, lihat 9-box dan laporan timnya.
- **Komite:** pilih orang, isi skor terkalibrasi (1 sampai 5) atau potensi, selalu dengan alasan. Kosongkan skor untuk kembali ke skor mentah.
- **Karyawan:** baca hasil yang terbit, lalu tekan **Saya sudah membaca**, boleh dengan tanggapan. Hanya sekali.

### Angka yang disimpan

- Disimpan saat tahap berpindah dari penilaian ke kalibrasi: departemen, versi rencana, skor target, skor kompetensi, skor mentah, potensi, dan rincian yang boleh ditampilkan (sesudah aturan anonimitas P2). Perubahan target, check-in, kompetensi, pengaturan, atau garis atasan sesudah itu tidak mengubah hasil.
- Siklus yang penilaiannya sudah ditutup sebelum P4 disimpan saat pertama kali dibaca (dihitung dengan data saat itu).
- Skor mentah tidak pernah ditulis ulang. Skor akhir = skor terkalibrasi bila ada, kalau tidak skor mentah. Skor terkalibrasi, potensi komite, dan alasan disimpan terpisah; alasan dan tanggapan karyawan disandikan dan masuk `dont_flash`.
- Kotak 9-box ditetapkan saat terbit. Pita kinerja: di bawah 2,5 rendah; 2,5 sampai di bawah 3,5 sedang; 3,5 ke atas tinggi.

### Siapa melihat apa

| Orang | Sebelum terbit | Sesudah terbit |
|---|---|---|
| Karyawan | tidak ada | skor akhir, skor target dan kompetensi, rincian dan komentar dengan aturan anonimitas P2, tanda "disesuaikan dalam kalibrasi" |
| Atasan | potensi yang ia beri; kelengkapan penilaian diri dan atasan | 9-box, hasil, dan sebaran timnya hari itu, tanpa rincian per jenis penilai |
| Anggota komite | hanya selama kalibrasi: angka departemennya, tanpa komentar, tanpa dirinya (selain itu 404) | tidak ada lewat halaman kalibrasi |
| HR (`performance.manage`) | seluruh perusahaan sejak penilaian ditutup, kecuali hasilnya sendiri | seluruh perusahaan |

Karyawan tidak pernah menerima potensi, kotak, skor mentah, atau alasan.

### Laporan

Penyelesaian target; penyelesaian penilaian diri dan atasan beserta pengakuan; tingkat respons 360 per hubungan (hanya jumlah); sebaran skor per departemen (tanpa memaksakan kurva); selisih antar penilai-atasan; hasil per orang; umur action item (jumlah dan hari, tanpa isi). Respons 360 dan selisih penilai hanya untuk HR. CSV per bagian dengan `safe_cell`, `no-store`, dan setiap unduhan diaudit.

### Untuk domain lain

`performance::approved_results(scope, cycle_id) -> Vec<ApprovedResult { cycle_id, employee_id, score, box_number, version }>`: hanya siklus terbit atau ditutup, hanya yang punya skor; `version` naik setiap kalibrasi mengubah hasil. Tidak ada yang menulis ke payroll.

### Keputusan produk (bisa dikoreksi)

- Potensi diisi atasan hanya selama penilaian dibuka, supaya atasan tidak bisa membaca apa pun tentang kalibrasi darinya. Sesudah itu hanya komite yang mengubahnya.
- Komite terikat ke data karyawan **dan** akun; harus karyawan aktif berakun. Anggota bisa diubah sampai hasil terbit.
- Simpanan kalibrasi dari halaman yang sudah basi ditolak (nomor revisi); isi yang sama tidak ditulis ulang.
- Terbit tetap boleh walau ada peserta tanpa skor atau potensi; mereka tidak masuk `approved_results` bila tanpa skor.
- Terbit tidak bisa dibatalkan. Tidak ada pengingat bagi yang belum mengakui.
- Atasan di laporan adalah atasan utama hari itu; delegasi tidak dipakai.

### Batas (jujur)

- Anggota komite yang juga penilai rekan atau bawahan seseorang bisa mengurangkan jawabannya sendiri dari rata-rata gabungan, sama seperti batas anonimitas P2.
- HR yang boleh mengatur komite bisa memasukkan dirinya dan mengalibrasi orang lain (bukan dirinya); setiap penunjukan dan perubahan diaudit dengan nama.
- HR tidak melihat hasilnya sendiri sebelum terbit lewat halaman dan CSV, tetapi administrator server atau basis data yang memegang `APP_KEY` bisa membaca semuanya.

### Belum dibangun

Layar aplikasi mobile; membatalkan penerbitan atau membuka ulang kalibrasi; kurva paksa; sumbu potensi dari kompetensi (dipakai potensi dari atasan); pengingat pengakuan; serah terima otomatis ke bonus atau payroll.

## Fase L1: yang dibangun (2026-12-17)

Menu **Pembelajaran** berisi **Pembelajaran saya** (`/lms/my-learning`, `self.view`) dan **Kursus** (`/lms/courses`, `lms.manage`, seluruh perusahaan). Migrasi: `2026_12_17_240000_create_lms_courses` (`lms_courses`, `lms_course_versions`, `lms_chapters`, `lms_lessons`, `lms_assignment_rules`, `lms_enrollments`, `lms_lesson_progress`) dan `2026_12_17_240100_grant_lms_permission` (`hr_manager`, termasuk perusahaan lama).

### Cara memakai

- **L&D:** buat draf kursus, tambahkan bab dan materi, terbitkan. Di tab Penugasan, tugaskan orang langsung atau buat aturan departemen, cabang, jabatan, atau orientasi karyawan baru. Di tab Peserta, lihat status, materi selesai, waktu belajar, dan tenggat; batalkan yang belum selesai.
- **Karyawan:** buka **Pembelajaran saya**, pelajari materi, tekan **Tandai selesai** per materi. Kursus selesai bila semua materi sudah ditandai.
- **Mengubah materi yang sudah terbit:** tekan **Buat versi baru**, ubah drafnya, terbitkan. Yang sudah ditugasi tetap di versinya, sampai pemegang `lms.manage` menekan **Pindahkan peserta** (sejak 2026-12-18): yang belum selesai mengulang dari awal di versi terbaru dengan tenggat yang sama, kemajuan dan percobaan lamanya disimpan sebagai riwayat, dan waktu belajarnya tetap terhitung.

### Berkas materi

| Jenis | Diterima (diperiksa dari isi) | Batas |
|---|---|---|
| Video | MP4 (`ftyp` merek MP4; QuickTime ditolak) | 200 MB |
| PDF | `%PDF-` | 25 MB |
| Presentasi | PPTX atau ODP tanpa makro (PPT lama ditolak) | 50 MB |

- Disimpan di disk privat `tenants/{id platform}/lms/{uuid}`, **tidak disandikan**: isinya materi pelatihan, bukan data pribadi, dan video harus bisa dibaca per bagian. Cadangan `tenants/` menyalinnya apa adanya.
- Disajikan hanya lewat `GET /lms/lessons/{lesson}/file` kepada peserta versi itu atau `lms.manage`; selain itu 404. Video `inline`, lainnya unduhan. Respons membawa `nosniff`, `Content-Security-Policy: sandbox; default-src 'none'`, dan `Cache-Control: private, no-store`; `Range` satu rentang (206/416) dipakai pemutar untuk melompat.
- Pratinjau PDF di halaman: peramban mengambil berkas lalu menampilkannya sebagai `application/pdf` (hanya atas permintaan orangnya).
- Batas unggah dinaikkan **hanya** di dua rute unggah materi (`LimitUploads` 202 MB, batas waktu 15 menit). Rute lain tetap 16 MB dan 30 detik.

### Waktu belajar

Pemutar mengirim denyut saat materi dibuka, lalu tiap 30 detik selama halaman terlihat dan orangnya aktif (sentuhan dalam 5 menit, atau video berjalan). Server tidak menerima angka dari peramban: ia menghitung selisih jamnya sendiri sejak denyut terakhir **orang itu** (di kursus mana pun), paling banyak 45 detik, dan nol bila selisihnya lebih dari 90 detik. Jadi mengirim lebih sering, membiarkan tab terbuka, atau membuka banyak kursus sekaligus tidak menambah waktu melebihi waktu nyata.

### Penugasan

- Aturan diterapkan saat disimpan, saat versi diterbitkan, dan tiap hari oleh `lms:assign` (07.45 WIB). Satu orang satu penugasan per kursus (unik per kursus, karyawan, putaran), sehingga menjalankan dua kali tidak menggandakan.
- Yang sudah keluar atau belum mulai tidak ditugasi; orientasi (`masuk sejak`) menugaskan begitu orangnya aktif.
- Penugasan yang dibatalkan L&D tidak dipasang lagi oleh aturan; L&D bisa menugaskan ulang (tetap di versi lamanya).
- Orang yang ditugasi mendapat satu notifikasi lonceng.

### Yang dipakai L2

- `lms_enrollments.round` (putaran; L2 menugaskan ulang dengan `round + 1`), `version_id`, `due_on`, `completed_on`, `cancelled_on`.
- `lms::study::finish` menandai selesai lewat `policies::all_done`; titik tempat kuis dan sertifikat menambahkan syarat.
- `lms::assign_courses::{apply_all, assign}`, `lms::policies::{matches, due_on}`, `EnrollmentRepository`, peristiwa `hrms.lms.course_completed.v1`.

### Keputusan produk (bisa dikoreksi)

- Judul dan deskripsi milik versi (ikut beku); wajib/tenggat milik kursus dan bisa diubah kapan saja untuk penugasan berikutnya. Kursus wajib harus punya tenggat (1–365 hari).
- Kursus yang pernah terbit tidak bisa dihapus, hanya diarsipkan (tidak ada penugasan baru; peserta tetap bisa belajar).
- Menyelesaikan materi butuh membukanya dulu, lalu menekan tombol; tidak otomatis dari video habis.
- Belum ada pengingat tenggat atau eskalasi: itu bagian `lms:daily` di L2.

### Batas (jujur)

- Video harus sudah berformat yang bisa diputar peramban (H.264/AAC dalam MP4). Tidak ada transcoding, subtitle, atau streaming adaptif, dan server hanya memeriksa wadah MP4-nya, bukan codec.
- Unggahan tidak bisa dilanjutkan bila putus; batas 15 menit per unggahan.
- Peserta bisa mengunduh dan menyalin materi; tidak ada DRM.
- Waktu belajar mengukur "halaman terbuka dan aktif", bukan perhatian. Orang bisa menandai selesai tanpa menonton habis.
- Berkas yang tersisa dari unggahan yang gagal sebagian (server mati di tengah) tidak disapu otomatis.

### Diverifikasi di peramban

Pada perusahaan uji sekali pakai, di Chrome sungguhan (bukan Chromium bawaan uji yang tidak bisa memutar H.264): membuat kursus dengan kelima jenis materi (video 28 MB), berkas palsu dan berkas melebihi batas ditolak, terbit, aturan dan penugasan manual, belajar sampai selesai, video diputar dan dilompati maju-mundur (respons 206), pratinjau dan unduhan, 404 sesudah penugasan dibatalkan, versi baru tidak mengubah materi peserta lama, dan lebar 375 px. Safari, Firefox, dan ponsel fisik belum dicoba.

### Belum dibangun

Kuis, sertifikat, kedaluwarsa, pengingat, eskalasi, laporan dan CSV (L2); layar aplikasi mobile; pembatalan massal; mengatur ulang urutan bab atau materi dengan seret.

## Fase L2: yang dibangun (2026-12-17)

Menu **Pembelajaran** bertambah **Sertifikat** (`/lms/certificates`) dan **Laporan belajar** (`/lms/reports`) untuk `self.view`, serta **Bank soal** (`/lms/question-bank`) untuk `lms.manage`. Editor kursus mendapat tab **Kuis**; halaman kuis peserta di `/lms/learning/{enrollment}/quiz`. Migrasi: `2026_12_17_250000_create_lms_quizzes_and_certificates` (`lms_questions`, `lms_quizzes`, `lms_quiz_items`, `lms_quiz_attempts`, `lms_certificates`; `lms_courses` bertambah pengaturan sertifikat, `lms_enrollments` bertambah percobaan tambahan dan tanggal pengingat/eskalasi). Job `lms:daily` berjalan 08.00 WIB.

### Cara memakai

- **L&D:** tulis soal di Bank soal (pilihan ganda 2-6 jawaban, atau benar/salah; topik opsional). Di kursus, tab **Kuis**: pilih soal, nilai lulus, batas percobaan, dan bila perlu batas waktu serta jumlah soal per percobaan; simpan, lalu terbitkan versinya. Di kartu **Pengaturan**: sertifikat (bawaan: terbit), masa berlaku dalam bulan (opsional), dan berapa hari sebelum habis kursus ditugaskan lagi (bawaan 30). Di tab **Peserta**: nilai, percobaan, sertifikat, dan **Beri percobaan lagi**.
- **Karyawan:** tandai semua materi selesai, buka kuis, **Mulai percobaan**, pilih jawaban, **Kirim jawaban**. Sertifikat diunduh dari **Sertifikat** atau kartu kursusnya.
- **Atasan:** **Laporan belajar** menampilkan timnya hari ini; lonceng datang saat anggota tim lewat tenggat.

### Kuis: aturan yang ditegakkan server

- Satu kuis per versi. Soal **disalin** saat versi terbit; mengubah atau mengarsipkan soal di bank hanya berpengaruh pada versi yang terbit sesudahnya. Versi terbit dan percobaannya tidak berubah. Terbit ditolak bila soal terpilih sudah diarsipkan atau jumlah soal per percobaan melebihi soal terpilih.
- Kuis terbuka sesudah semua materi ditandai selesai. Kursus selesai hanya bila lulus.
- Soal dan urutan pilihan diacak per percobaan (benar/salah tetap "Benar, Salah"). Peserta menerima pilihan menurut urutan acak dan mengirim posisinya; **kunci jawaban tidak pernah dikirim ke peserta, juga sesudah mengirim** (yang tampil hanya nilai dan lulus/tidak).
- Waktu dihitung server sejak percobaan dimulai; kiriman diterima sampai 10 detik sesudah batas (waktu tempuh), sesudah itu ditolak dan percobaan terpakai dengan nilai 0. Percobaan yang ditinggalkan ditutup saat halaman dibuka lagi atau oleh `lms:daily`.
- Satu percobaan berjalan per penugasan: menekan Mulai dua kali atau membuka dua tab memberi percobaan yang sama; kiriman pertama yang berlaku.
- Lulus bila `benar x 100 >= nilai lulus x jumlah soal` (tepat di ambang = lulus); persen ditampilkan dibulatkan ke bawah.
- Percobaan habis dan belum lulus: pemegang `lms.manage` diberi tahu; L&D bisa memberi satu percobaan lagi.

### Sertifikat

- Terbit otomatis saat penugasan selesai (bila kursusnya bersertifikat), memuat nama, nomor karyawan, judul, versi, nilai, tanggal terbit, masa berlaku, nomor seri, dan nama perusahaan saat itu. Satu per penugasan.
- Nomor seri 16 huruf/angka acak (`XXXX-XXXX-XXXX-XXXX`), unik di basis data; tidak ditulis ke audit atau outbox.
- PDF dibuat saat diunduh (tidak disimpan sebagai berkas), A4 mendatar. Hanya pemiliknya (akun yang tertaut ke karyawan yang masih bekerja) atau `lms.manage` yang bisa mengunduh atau mencarinya lewat nomor seri; selain itu 404 atau "tidak ada". Setiap unduhan diaudit.
- Masa berlaku dihitung dalam bulan kalender dari tanggal terbit.

### Pekerjaan harian `lms:daily`

1. Menutup percobaan yang waktunya habis.
2. **Penugasan ulang:** `renew_days` sebelum sertifikat habis (atau sesudahnya bila terlewat) kursus ditugaskan lagi di versi terbit terbaru, putaran berikutnya, tenggat = tanggal habisnya (atau tenggat kursus, atau 30 hari, bila sudah lewat). Sekali per sertifikat. Kursus diarsipkan atau orang yang sudah keluar dilewati.
3. **Pengingat:** sekali, 0-3 hari sebelum tenggat (tidak pada hari ditugaskan).
4. **Eskalasi:** sekali, sesudah tenggat lewat: ke pesertanya, atasan utamanya hari itu, dan pemegang `lms.manage` (yang keduanya sekaligus mendapat satu).

Yang sudah keluar, belum mulai, atau akunnya disuspend tidak diingatkan dan tidak dieskalasi. Menjalankan dua kali tidak mengirim apa pun dua kali.

### Laporan

`lms.manage` melihat seluruh perusahaan; selain itu atasan melihat bawahan utamanya hari ini. Bagian: penyelesaian per kursus, skor kuis, per karyawan (termasuk waktu belajar), per departemen (termasuk waktu belajar total dan rata-rata), bukti pelatihan (setiap penugasan: cabang, versi, tanggal ditugaskan, tenggat, selesai, nilai), dan sertifikat berakhir/akan berakhir dalam 90 hari. Penyelesaian memakai penugasan terbaru tiap orang yang masih bekerja; bukti memuat semua penugasan, termasuk yang sudah keluar. Nomor seri hanya untuk `lms.manage`. CSV per bagian dengan `safe_cell`, `no-store`, dan diaudit.

### Keputusan produk (bisa dikoreksi)

- Peserta tidak melihat jawaban benar atau jawaban mana yang salah.
- Sertifikat bawaan menyala untuk setiap kursus; masa berlaku kosong berarti tanpa batas.
- Percobaan tambahan diberikan satu per satu oleh L&D, hanya bila habis.
- Atasan di laporan dan eskalasi adalah atasan utama hari itu; delegasi tidak dipakai.
- Nilai di laporan adalah nilai terbaik; rata-rata kuis adalah rata-rata nilai terbaik tiap peserta.

### Yang dipakai domain lain

Peristiwa `hrms.lms.certificate_issued.v1` (`certificate_id`, `enrollment_id`, `employee_id`, `course_id`, `version_id`, `expires_on`; tanpa nomor seri). Belum ada konsumennya (onboarding belum membacanya).

### Batas (jujur)

- Tidak ada anti-kecurangan: tanpa proktor atau penguncian tab; peserta bisa memotret soal. Bank kecil membuat percobaan ulang mudah ditebak.
- Pemegang `lms.manage` melihat kunci jawaban, jadi nilainya sendiri sebagai peserta tidak berarti banyak.
- Jawaban tidak disimpan sebelum dikirim: menutup halaman membuang pilihan; bila waktunya lalu habis, nilainya 0.
- PDF hanya memuat huruf Latin-1 (karakter lain tercetak "?"), tanpa logo, tanda tangan, atau QR; tidak ada halaman verifikasi publik (pencarian hanya di dalam aplikasi).
- Sertifikat tidak bisa dicabut, dikoreksi, atau diterbitkan ulang manual.
- Penyelesaian sebelum migrasi L2 tidak mendapat sertifikat surut.
- Pemberitahuan lewat lonceng; surel hanya bila perusahaan menyalakan jenis "lainnya" di pengaturan notifikasi (bawaan mati). Belum ada jenis atau templat surel khusus LMS.
- Daftar bukti pelatihan di layar menampilkan 100 baris pertama; CSV memuat semua. Laporan dihitung saat dibuka, tanpa halaman atau cache; belum diuji dengan data besar.

### Diverifikasi di peramban

Pada perusahaan uji sekali pakai, di Chrome: menulis tiga soal (soal kosong ditolak), mengatur sertifikat 12 bulan dan kuis (70%, 2 percobaan, 5 menit; kuis tanpa soal ditolak), terbit dan menugaskan; belajar, gagal, mengulang, lulus; dua tab menghasilkan satu percobaan; tidak ada kunci di 22 respons yang diterima peserta; unduh PDF sertifikat, ditolak (404) untuk karyawan lain; percobaan habis lalu ditambah L&D; laporan dan keenam CSV sebagai L&D, lingkup tim sebagai atasan, 404 untuk yang tidak membawahi siapa pun; pencarian nomor seri; `lms:daily` dijalankan untuk penugasan ulang, pengingat, dan eskalasi, lalu dijalankan lagi tanpa kiriman baru; lebar 375 px pada bank soal dan dialognya, editor kuis, peserta, kuis berjalan, sertifikat, pembelajaran saya, pemutar, dan laporan. Tiga cacat ditemukan dan diperbaiki: spasi hilang di pesan lulus, tab laporan keluar dari bingkainya di ponsel, dan tenggat di pemberitahuan penugasan tertulis dalam format ISO. Batas waktu yang lewat dan nilai tepat di ambang diuji di tes otomatis, bukan di peramban. Safari, Firefox, dan ponsel fisik belum dicoba.

### Belum dibangun

Layar aplikasi mobile untuk LMS; grafik dasbor; saringan laporan per periode atau cabang; angka LMS di dasbor `analytics`; konsumen peristiwa sertifikat; SCORM/xAPI; impor soal massal; jenis soal selain pilihan ganda tunggal dan benar/salah.
