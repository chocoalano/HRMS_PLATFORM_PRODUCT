# Hasil 7 — penerapan tujuh keputusan produk (laporan agen penerap, 2026-12-18)

Keputusan: [keputusan-perburuan-bug](../../superpowers/specs/2026-12-18-keputusan-perburuan-bug.md). Laporan agen aslinya berbahasa Inggris; ini salinan ringkasnya. Semua jalur relatif terhadap `HRMS/`.

## 1. Batas kasbon akumulatif
- Sebelum: 3 tes baru di `cash_advance/tests/flow_tests.rs` gagal (43 lulus, 3 gagal) dan tes halaman baru gagal.
- Perubahan: `owed_principal` (`domain/policies.rs:17`); pemeriksaan saat mengajukan dan menyetujui (`application/services/request_cash_advance.rs`); pesan dan properti `available` (`delivery/http/handlers.rs`); petunjuk "Masih bisa dipinjam" (`cash-advance/pages/cash-advance/Index.vue`, `schemas/labels.ts`).
- Tes: `what_is_asked_agreed_and_still_owed_counts_against_one_ceiling`, `what_is_left_to_borrow_is_told_to_the_borrower_only`, `agreeing_is_held_to_the_ceiling_too`, tes SSR "what may still be borrowed".

## 2. Peringatan "Buka penilaian"
- Sebelum: 2 tes halaman baru gagal.
- Perubahan: `unscored` (`performance/schemas/performance.ts`), teks dialog dan langkah panduan (`pages/performance/Cycle.vue`).
- Tes: `describe('opening reviews')` di `pages.test.ts` (3 tes).

## 3. Kursi lowongan terbuka lagi
- Sebelum: 16 lulus, 8 gagal sesuai harapan. Sesudah: ats, employees, testing, tenancy 675 lulus.
- Perubahan: port `NoShows` (`employees/application/ports.rs`) dipanggil saat hapus, ubah formulir, impor, dan pekerjaan/persetujuan kepegawaian; `return_seat` (`ats/application/services/manage_requisitions.rs`), adaptor `ats/infrastructure/seat_returns.rs`, didaftarkan di `src/app.rs`; konversi yang dikembalikan tidak lagi mengklaim kursi; migrasi `2026_12_18_100000_remember_a_seat_given_back`; dokumen arsitektur.
- Tes (`ats/tests/conversion_flow_tests.rs`): sembilan, termasuk hapus sebelum mulai, akhiri lewat formulir/berkas/pekerjaan harian, hapus lewat API, lowongan ditutup manual hanya berkurang satu, lowongan terpenuhi saat ditahan kembali ke ditahan, dan yang sudah mulai lalu keluar tetap dihitung.
- Batas yang diketahui: "belum mulai" = status `incoming`; calon yang tanggal mulainya lewat diaktifkan `employees:start` per jam sehingga mengakhirinya tidak membuka kursi; `incoming` → nonaktif → diakhiri tidak tercakup; laporan rekrutmen masih menghitung direkrut; tidak ada event integrasi saat membuka kursi; kandidat tetap "diterima"; lowongan terpenuhi sebelum perubahan ini dibuka kembali sebagai Dibuka; hanya konversi terakhir yang dibatalkan; konversi dan persetujuan pemutusan yang bersamaan bisa deadlock sangat jarang (PostgreSQL menggagalkan salah satunya, tanpa kerusakan data).

## 4. Perubahan data sebelum tanggal mulai
- Perilaku tidak berubah; tes pengunci lulus apa adanya.
- Perubahan: baris keputusan di `docs/04_Architecture/Domain_Modular_Architecture.md:353`.
- Tes: `someone_yet_to_start_may_ask_for_their_bank_details_and_hr_decides` (`employees/tests/profile_change_tests.rs`, web dan API).

## 5. Pindahkan peserta ke versi terbaru
- Sebelum: 2 tes Rust baru gagal, 3 tes frontend gagal.
- Perubahan: `movable` dan `move_learners` (`lms/application/services/assign_courses.rs`); waktu belajar versi lama tetap di laporan (`report_learning.rs`); rute `POST /lms/courses/{course}/version-moves` (`src/routes/web.rs`); tombol, dialog, tur, panduan (`CourseEditor.vue`, `schemas/lms.ts`); migrasi `2026_12_18_110000_remember_who_was_moved_to_a_newer_version`; dokumen arsitektur dan spesifikasi Task 009.
- Tes: `lms/tests/move_tests.rs` (dua) dan tes frontend di `pages/lms.test.ts`.
- Batas yang diketahui: hak mengelola LMS berlaku se-perusahaan sehingga pengguna dibatasi cabang ditolak seluruhnya (403); yang dipindah tampil "putaran 2" dan tautan ke pendaftaran lama 404; tidak ada event `course_assigned`; yang sudah keluar tidak dipindah; kursus diarsipkan tidak bisa dipindah; tambahan percobaan kuis di-reset; pengingat dan eskalasi yang sudah terkirim tidak diulang.

## 6. Sesi di luar jam tidak ditutup keesokan harinya
- Sebelum: tes pairing dan kiosk menghasilkan `["in","out","in","out","in"]` alih-alih `["in","out","in","in","out"]`. Sesudah: attendance 180 lulus.
- Perubahan: `after_the_days_work` (`attendance/domain/day.rs`), dipakai di `pairing.rs` dan `record_punch.rs`.
- Tes: tiga (dua di pairing/kiosk, satu bahwa sesi malam pertama dan arah eksplisit tetap menutup).
- Batas: panggilan darurat yang selesai lewat tengah malam kini dihitung kedatangan baru (HR mengoreksi); ketukan web/ponsel dengan "pulang" eksplisit tetap menutup dalam 18 jam; mesin di luar jam sampai ke tinjauan HR setelah 18 jam.

## 7. Salin minggu sebelumnya memakai jam shift terbaru
- Sebelum: 17 lulus, 2 gagal. Sesudah: 246 lulus (termasuk keputusan 4).
- Perubahan: `attendance/application/services/manage_roster.rs`, penolakan baru `CopyOverlap` (`domain/errors.rs`, `delivery/http/handlers.rs`), langkah panduan di `rosters/Index.vue`, spesifikasi Task 004.
- Tes: `copying_last_week_takes_each_shifts_hours_as_they_are_now`, `copying_a_week_is_refused_when_the_hours_of_now_overlap`.
- Batas: bila jam baru membuat dua shift terpisah bentrok, seluruh salinan ditolak untuk semua yang dipilih.

## Verifikasi agen
- Rust (domain disentuh): 945 lulus, 0 gagal; vitest related 6 berkas/109 tes; arsitektur + tur 113; clippy, fmt, types:check, check, build bersih.
- Migrasi tenant dev: 97 → 99; tiga kolom baru ada; tenant dev tidak punya baris terdampak.
- Database, role, dan storage tes sama dengan keadaan awal. Tidak ada perintah git, tidak ada `.env` yang diubah. Tidak ada uji peramban. `ess_mobile` tidak diubah.
- Catatan mesin: ruang disk sempat turun ke sekitar 280 MB sehingga satu kompilasi memakan 31 menit.
