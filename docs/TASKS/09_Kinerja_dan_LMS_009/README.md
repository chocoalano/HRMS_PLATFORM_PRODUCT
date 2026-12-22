# Task 009 — Performance Management dan LMS

**Status:** `PARTIAL_RUNTIME` (Fase P1: siklus, target, check-in; P2: penilaian 360 dan skor; P3: 1-on-1, umpan balik, kudos; P4: kalibrasi, 9-box, terbit, laporan; L1: kursus, materi, penugasan; L2: kuis, sertifikat, pengingat dan eskalasi, laporan belajar)  
**Fase:** P3  
**Owner:** HRBP + L&D  
**Dependensi:** 003, 006

Rancangan, keputusan, dan batas tiap fase ada di [rancangan Task 009](../../superpowers/specs/2026-12-17-task-009-performance-lms-design.md), bagian "Fase P1" sampai "Fase L2". Keputusan tiap mutation ada di [arsitektur §10](../../04_Architecture/Domain_Modular_Architecture.md).

## Yang sudah ada (2026-12-17)

| Fase | Isi |
|---|---|
| P1 | Siklus kinerja, peserta, pustaka kompetensi berubrik, target KPI/OKR berjenjang (bobot 100), persetujuan atasan, check-in berbukti, pengingat |
| P2 | Usulan rekan penilai; penilaian diri, atasan, 360 anonim dengan ambang; skor akhir |
| P3 | 1-on-1 dan action item, umpan balik tiga kelas privasi, dinding kudos |
| P4 | Komite dan kalibrasi beralasan, potensi, 9-box, terbit dan pengakuan, hasil-disetujui untuk domain lain, laporan kinerja CSV |
| L1 | Kursus, bab, materi (video, PDF, presentasi, tautan, teks), versi, penugasan manual dan aturan, pemutar, waktu belajar |
| L2 | Bank soal, kuis per versi, percobaan berbatas waktu dan jumlah, sertifikat PDF bernomor seri dengan masa berlaku dan penugasan ulang, pengingat dan eskalasi, laporan belajar CSV |

## Belum ada

- Layar aplikasi mobile untuk kinerja dan pembelajaran.
- Persetujuan target dan rekan penilai tidak lewat mesin persetujuan bersama (`approvals`): alurnya sendiri di dalam domain, tanpa delegasi dan tanpa tenggat persetujuan.
- Angka kinerja dan belajar di dasbor `analytics`; grafik dasbor belajar (laporan berupa daftar dan CSV).
- Serah terima hasil kinerja ke bonus, promosi, atau payroll: hanya antarmuka `performance::approved_results`; belum ada pemakainya.
- Konsumen peristiwa `hrms.lms.certificate_issued.v1` (onboarding atau kepatuhan belum membacanya).
- Aturan penugasan per jenjang atau golongan (yang ada: departemen, cabang, jabatan, karyawan baru).
- Kinerja: membatalkan penerbitan atau membuka ulang kalibrasi, kurva paksa, sumbu potensi dari kompetensi, pengingat pengakuan hasil, pengingat pertemuan, mengubah umpan balik terkirim, mengingatkan penilai secara manual.
- LMS: mencabut, mengoreksi, atau menerbitkan ulang sertifikat; sertifikat surut untuk penyelesaian sebelum L2; halaman verifikasi sertifikat publik; anti-kecurangan kuis; SCORM/xAPI; impor soal massal; transcoding video dan subtitle; pembatalan penugasan massal; saringan laporan per periode atau cabang.
- Templat surel khusus kinerja dan LMS (pemberitahuan lewat lonceng; surel hanya bila jenis "lainnya" dinyalakan).

Batas yang perlu diketahui sebelum dipakai (anonimitas 360, privasi catatan, PDF hanya huruf Latin-1, nilai kuis L&D sendiri, dan lain-lain) ditulis di bagian "Batas (jujur)" tiap fase pada rancangan.

## Panduan per peran

### HR (`performance.manage`)

1. **Kompetensi:** tulis kompetensi dan arti lima tingkatnya.
2. **Siklus kinerja:** buat draf, pilih kompetensi, tulis target perusahaan dan departemen, **Buka penyusunan target**, lalu **Mulai masa berjalan**.
3. **Buka penilaian**, pantau jumlah yang sudah mengirim, **Tutup penilaian**.
4. Tambahkan anggota komite; sesudah kalibrasi **Terbitkan hasil**, lalu **Tutup siklus**.
5. **Laporan kinerja:** unduh CSV.

### L&D (`lms.manage`)

1. **Bank soal:** tulis soal pilihan ganda atau benar/salah.
2. **Kursus:** buat draf, isi bab dan materi; di tab **Kuis** pilih soal, nilai lulus, batas percobaan dan waktu; di **Pengaturan** atur tenggat, sertifikat, masa berlaku, dan penugasan ulang; **Terbitkan**.
3. Tab **Penugasan:** pilih orang atau buat aturan departemen, cabang, jabatan, atau orientasi.
4. Tab **Peserta:** pantau status, nilai, sertifikat; **Beri percobaan lagi** bila habis.
5. **Laporan belajar** dan **Sertifikat** (cari nomor seri).

### Atasan

1. **Target tim:** setujui atau kembalikan target bawahan; isi potensi saat penilaian dibuka.
2. **Penilaian saya** dan **Rekan penilai:** nilai bawahan, setujui usulan rekan.
3. **1-on-1** dan **Umpan balik:** jadwalkan pertemuan, catat action item.
4. Sesudah terbit: **9-box** dan **Laporan kinerja** tim.
5. **Laporan belajar:** penyelesaian dan keterlambatan tim; lonceng datang saat bawahan lewat tenggat kursus.

### Karyawan

1. **Target saya:** tulis target sampai bobot 100, kirim, lalu isi check-in.
2. **Penilaian saya:** nilai diri, rekan, atau atasan.
3. **Hasil saya:** baca, lalu **Saya sudah membaca**.
4. **Pembelajaran saya:** pelajari materi, **Tandai selesai**, kerjakan kuis; unduh sertifikat di **Sertifikat**.

### Komite kalibrasi

**Kalibrasi:** pilih orang, ubah skor atau potensi dengan alasan.

### Operator

- Job harian (WIB): `performance:reminders` 07.30, `lms:assign` 07.45, `lms:daily` 08.00. Semuanya aman dijalankan ulang.
- Berkas materi dan bukti ada di `storage/app/private/tenants/`; sertifikat tidak disimpan sebagai berkas.

## Architecture placement

- Backend owner: `src/domains/performance` dan `src/domains/lms`.
- Frontend owner: `resources/js/domains/performance` dan `resources/js/domains/lms`.
- Calibration/anonymous review/quiz policy adalah domain service; dashboard memakai analytics public contract.

## Fondasi

- Performance cycle, goal, review, calibration, learning assignment, dan certificate semuanya versioned dan scoped.
- Evidence dan feedback memiliki privacy class; 360 anonymity tidak boleh dibuka oleh manager/administrator.
- Hasil performance menjadi approved input untuk bonus/promotion, bukan direct payroll write.

## Masterdata

- Performance cycle, KPI/OKR, weight, metric, calculation method, competency rubric.
- Reviewer relationship, 360 anonymity threshold, feedback, 1-on-1 agenda/action item.
- Calibration committee, potential/performance score, nine-box quadrant.
- Course, module/content, mandatory audience, quiz/question bank, pass score, certificate, expiry/re-certification.

## Logika bisnis

1. Goal weight total 100%; progress memiliki cadence dan reminder.
2. KPI mendukung maximize/minimize/binary dengan formula/test vector.
3. Review memiliki self/manager/peer/subordinate path dan confidentiality threshold.
4. Calibration menghasilkan raw vs calibrated score, reason, committee audit.
5. Mandatory learning memberi due date, retake, escalation, completion evidence, certificate lifecycle.
6. Performance result hanya dapat dikirim ke compensation/payroll setelah cycle approved.

## Integrasi & pelaporan

- Org graph menentukan manager/reviewer; notification dan approval memakai workflow engine.
- Learning content memakai secure object reference; certificate event dapat dipakai onboarding/compliance.
- Reports: goal completion, review completion, score distribution/bias, 360 response, 1-on-1 action aging, nine-box, course completion, quiz score, certificate expiry.
- Manager dashboard hanya menampilkan team scope; HR/L&D report memakai privacy policy.

## Goals penerapan

- Performance review bukan formalitas: goal/check-in/evidence/action item tercatat.
- L&D dapat membuktikan SOP/orientation completion cabang jauh.
- Reviewer confidentiality dan calibration dapat diaudit.
- Bonus/promotion decision memiliki lineage ke approved performance snapshot.

## Dokumentasi penggunaan

### Employee

1. Review goal, update progress/evidence, isi self-assessment.
2. Ikuti course/quiz, cek score, certificate, dan due date.

### Manager

- Review goal/check-in, beri feedback, catat 1-on-1 action, dan selesaikan evaluation dalam SLA.

### HR/L&D

- Buka cycle, assign course, monitor exception, jalankan calibration, publish approved result.

### Troubleshooting

- Score tidak sesuai: cek formula, weight total, evidence, dan cycle version.
- 360 bocor: cek anonymity threshold dan field-level permission.
- Certificate hilang: cek bahwa penugasannya selesai (semua materi dan lulus kuis), kursusnya berpengaturan sertifikat saat diselesaikan, dan akun orangnya tertaut ke data karyawan yang masih bekerja. Penyelesaian sebelum Fase L2 tidak bersertifikat; penerbitan ulang belum ada.
- Kuis tidak bisa dimulai: semua materi harus ditandai selesai; percobaan yang habis hanya bisa ditambah L&D.
- Pengingat atau penugasan ulang tidak muncul: pastikan penjadwal aplikasi berjalan (`lms:daily`).


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9). Yang dicentang diperiksa pada 2026-12-17 dengan membaca dan mencari di kode; tes struktur otomatis tidak dijalankan.

- [x] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya. (Satu-satunya impor langsung: `src/routes/web.rs` ke handler, seperti domain lain.)
- [x] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [x] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key. Task ini tidak punya job antrean, hanya perintah terjadwal yang berjalan per tenant; pemberitahuannya berkunci idempotensi, tetapi metadata job tidak diuji tersendiri.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya. Kosong, error formulir, dan penolakan izin (403/404) diuji untuk alur utama; belum untuk keempat keadaan di setiap halaman, terutama pending.
- [x] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus. `types:check` dan `build` lulus; `cargo test` dan `npm test` penuh serta tes arsitektur sengaja tidak dijalankan (atas permintaan: hanya tes bagian yang diubah).
