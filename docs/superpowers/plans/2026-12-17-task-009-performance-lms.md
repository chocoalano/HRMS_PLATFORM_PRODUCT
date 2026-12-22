# Task 009 — Performance Management dan LMS: Rencana Kerja

> **Untuk pelaksana:** kerjakan berurutan P1 → P2 → P3 → P4 → L1 → L2; tiap fase diverifikasi sebelum fase berikutnya (fase berbagi rute, izin, migrasi, dan berkas snapshot). Tulis tes lebih dulu untuk aturan murni. Langkah dicentang saat selesai.

**Tujuan:** target sampai hasil terbit, dan pembelajaran sampai sertifikat, di HRMS.

**Arsitektur:** dua domain yang kerangkanya sudah ada, `performance` dan `lms` (`src/domains/<d>`, `resources/js/domains/<d>`). Struktur organisasi dibaca lewat antarmuka publik `organization`/`employees`; tidak memakai `approvals`; tidak menulis ke `payroll`.

**Teknologi:** Laravel for Rust, PostgreSQL per tenant, Inertia + Vue 3 + shadcn-vue.

**Spec:** `docs/superpowers/specs/2026-12-17-task-009-performance-lms-design.md`

## Batasan global

- Sama dengan "Batasan global" di `docs/superpowers/plans/2026-12-16-task-008-ats-onboarding.md` (arsitektur, migrasi tenant, audit/outbox/idempotensi, shadcn-vue + `guide` + `tour` + empat keadaan, `tenancy::today()`, tanpa git, kebersihan database uji).
- **Tes hanya untuk berkas yang diubah.** Tidak ada `cargo test` atau `npm test` penuh.
- Unggahan hanya lewat `shared/files`, jenis dibaca dari isi; tes memakai disk palsu.
- Izin `performance.manage` dan `lms.manage` diberikan ke `hr_manager`, lingkup seluruh perusahaan.
- Nilai bawaan siklus: bobot KPI/kompetensi 70/30; skala 1–5; atasan 50, diri 10, rekan 25, bawahan 15; ambang anonim 3 (minimum 3); batas capaian 120%.

## Tinjauan fokus

- Pergantian atasan di tengah siklus: penilaian dan persetujuan target pindah ke atasan baru; yang sudah dikirim tetap. Tes di P1 dan P2.
- Karyawan keluar atau masih `incoming`: tidak diikutkan, tidak diminta menilai, tidak dikejar pengingat. Tes di P1, P2, L1.
- Kelompok anonim tepat di ambang, lalu satu penilai keluar: kelompok di bawah ambang tidak tampil. Tes di P2.
- Kuis dibuka di dua tab atau dikirim lewat batas waktu: satu percobaan, jawaban terlambat ditolak. Tes di L2.
- Kursus diubah setelah ditugaskan: peserta tetap pada versi lama; materi tidak hilang di tengah jalan. Tes di L1.

## P1 — Siklus, peserta, kompetensi, target, check-in

**Berkas:** migrasi `create_performance_goals`; `domain/{cycle,goal,checkin,competency,policies,errors,repositories}.rs`; `application/{commands,ports,services/*,jobs}.rs`; `delivery/http/*`; rute di `src/routes/web.rs`; halaman `performance/{cycles,cycle,competencies,my-goals,team-goals}`; dokumen arsitektur §10.

**Antarmuka yang dipakai fase berikutnya:**
- `CycleStatus::{Draft,GoalSetting,InProgress,Review,Calibration,Published,Closed}`, hanya maju satu langkah.
- `CycleSettings` (dibekukan saat keluar dari `Draft`), tabel peserta `(cycle_id, employee_id, manager_employee_id)`.
- `policies::kpi_achievement(direction, target, actual, cap) -> Decimal` dan `policies::weighted_score(&[(weight, achievement)]) -> Decimal`.

- [x] Tes aturan murni: maximize 80/100 = 80%; maximize 150/100 = 120% (batas); minimize target 5 aktual 4 = 120% (125% dipotong); minimize aktual 0 = 120%; binary = 0 atau 100%; target 0 pada maximize ditolak; bobot 99 atau 101 ditolak; transisi status melompat ditolak.
- [x] Migrasi, entitas, repositori, layanan (buat siklus, buka, peserta, kompetensi berubrik, target KPI/OKR berjenjang, ajukan, setujui/kembalikan, check-in dengan bukti, pengingat `performance:reminders`).
- [x] Tes layanan/HTTP: hanya atasan peserta atau `performance.manage` yang menyetujui; diri sendiri tidak; target orang lain 404; ubah target disetujui = diajukan ulang; klik ganda satu data.
- [x] Halaman, menu, panduan, migrasi dev, uji peramban, gerbang (clippy, fmt, tes terkait, types, check, build), bersih-bersih.

## P2 — Penilaian diri, atasan, 360 anonim, skor

**Antarmuka:** tabel `performance_review_assignments` (penilai, hubungan, draf), `performance_anonymous_responses` (tanpa id penilai, tanpa id penugasan, tanpa waktu atau tanggal, id acak), `performance_peer_proposals`; `policies::final_score(kpi, competency, &CycleSettings)`; `policies::combine_groups(&[GroupScore], min) -> Vec<ShownGroup>`; `score_reviews::computed`.

- [x] Tes aturan: kelompok di bawah ambang disembunyikan; rekan+bawahan digabung bila jumlahnya ≥ ambang; selain itu dikeluarkan dan bobot dinormalkan ke 100; skor akhir 70/30.
- [x] Tes anonimitas: setelah kirim, tidak ada baris di `performance_anonymous_responses`, audit, atau outbox yang memuat id penilai atau id penugasan; tidak ada waktu atau tanggal sama sekali; draf terhapus; kirim ulang ditolak.
- [x] Penugasan (diri, atasan, bawahan otomatis; rekan diusulkan lalu disetujui atasan; daftar terkunci saat review dibuka), formulir, pengingat; selama penilaian HR hanya melihat jumlah pengirim, skor hanya sesudah ditutup (lihat rancangan "Fase P2").
- [x] Halaman `performance/{my-reviews,review-form,peer-proposals,results}`, peramban, gerbang, bersih-bersih.

## P3 — 1-on-1, action item, umpan balik, kudos

- [x] Tes privasi: catatan pribadi atasan tidak pernah ada di respons bawahan atau HR; umpan balik "hanya penerima" tidak tampil ke atasan; kudos tampil se-perusahaan; action item orang lain 404.
- [x] Pertemuan (agenda, catatan bersama, catatan pribadi terenkripsi), action item (pemilik, tenggat, status, pengingat), umpan balik tiga kelas privasi, dinding kudos.
- [x] Halaman `performance/{one-on-ones,meeting,feedback,kudos}`, migrasi dev, peramban (termasuk 375 px), gerbang, bersih-bersih (lihat rancangan "Fase P3").

## P4 — Kalibrasi, 9-box, terbit, hasil-disetujui, laporan

**Antarmuka publik domain:** `performance::approved_results(cycle_id) -> Vec<ApprovedResult { cycle_id, employee_id, score, box, version }>`, hanya untuk siklus `Published`/`Closed`.

- [x] Tes: bukan anggota komite atau di luar cakupan 404; anggota tidak mengkalibrasi diri; tanpa alasan ditolak; skor mentah tidak berubah; karyawan tidak melihat apa pun sebelum terbit; CSV memakai `safe_cell`; manajer hanya timnya.
- [x] Komite, kalibrasi beserta riwayat alasan, potensi oleh atasan, 9-box, distribusi per departemen, terbit, pengakuan karyawan, laporan (penyelesaian, distribusi, selisih penilai, respons 360, umur action item) dan CSV.
- [x] Halaman `performance/{calibration,nine-box,my-result,reports}`, peramban, gerbang, bersih-bersih.

## L1 — Kursus, materi, versi, penugasan, kemajuan

**Antarmuka:** `CourseVersion` (terbit = beku), tabel `enrollments (course_version_id, employee_id, due_on, source)`; `policies::matches(rule, employee) -> bool`; job `lms:assign`.

- [x] Tes: terbit tanpa materi ditolak; edit setelah terbit membuat versi baru; aturan departemen/cabang/jabatan/karyawan baru; job dua kali tidak menggandakan; berkas materi hanya untuk peserta atau `lms.manage`; jenis berkas palsu ditolak; denyut durasi dibatasi per selang.
- [x] Kursus → bab → materi (MP4, PDF, presentasi, tautan, teks), penyajian berkas lewat aplikasi (periksa dukungan range untuk video lebih dulu), penugasan manual dan aturan, kemajuan.
- [x] Halaman `lms/{courses,course-editor,my-learning,player}`, peramban, gerbang, bersih-bersih.

## L2 — Kuis, sertifikat, kedaluwarsa, eskalasi, laporan

**Antarmuka:** `policies::grade(&questions, &answers) -> Score`; sertifikat `(serial UNIQUE, employee_id, course_version_id, issued_on, expires_on)`; job `lms:daily`.

- [x] Tes: respons sebelum dikumpulkan tidak memuat kunci; lewat batas waktu ditolak server; batas percobaan; lulus di nilai ambang tepat; serial unik; penugasan ulang sebelum kedaluwarsa hanya sekali; terlambat naik ke atasan dan `lms.manage` sekali.
- [x] Bank soal, percobaan, PDF sertifikat (`shared/files/pdf.rs`), pencarian serial, `lms:daily`, laporan (penyelesaian, nilai, durasi per karyawan/divisi, akan kedaluwarsa) dan CSV.
- [x] Halaman `lms/{question-bank,quiz,certificates,reports}`, peramban, README Task 009 dan checklist diisi jujur, gerbang, bersih-bersih.
