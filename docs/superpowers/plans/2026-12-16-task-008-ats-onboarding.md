# Task 008 — ATS, Onboarding, dan Dokumen HR: Rencana Kerja

> **Untuk pelaksana:** kerjakan tugas demi tugas; tiap langkah bercentang. Fase A1 sampai A5 dikerjakan berurutan dan tiap fase diverifikasi mandiri sebelum fase berikutnya (fase berbagi rute, izin, migrasi, dan berkas snapshot). Rincian A2 sampai A5 ditulis penuh ketika fasenya dimulai, karena antarmukanya bergantung pada kode yang lahir di fase sebelumnya; di sini hanya cakupan dan antarmuka kunci.

**Tujuan:** rekrutmen dari requisition sampai hari pertama di HRMS, tanpa halaman karier publik.

**Arsitektur:** satu domain `ats` (backend `src/domains/ats`, frontend `resources/js/domains/ats`), persetujuan memakai domain `approvals`, surat dan tanda tangan memakai layanan `employees` yang ada, berkas lewat `shared/files`, tanggal lewat `tenancy::today()`.

**Teknologi:** Laravel for Rust, PostgreSQL per tenant, Inertia + Vue 3 + shadcn-vue.

**Spec:** `docs/superpowers/specs/2026-12-16-task-008-ats-onboarding-design.md` (termasuk §6a, keputusan yang mengikat).

## Batasan global

- Ubah `docs/04_Architecture/Domain_Modular_Architecture.md` lebih dulu bila perlu tempat baru; tes arsitektur (`src/testing/architecture_tests.rs`, `resources/js/architecture.test.ts`) tidak dilonggarkan; port tidak boleh bernama `repository()`.
- Migrasi tenant baru hanya berkas baru di `database/tenant/` (`YYYY_MM_DD_HHMMSS_nama.rs`, setelah `2026_12_16_130000_create_tenant_settings`), `tenant_id` di tiap tabel, tanpa kunci asing ke tabel pusat; naikkan `NEWEST_MIGRATION` di `src/shared/tenancy/runtime.rs`; jalankan `cargo run -- tenants:migrate` di SSO-AUTH dengan bukti sebelum/sesudah.
- Tiap mutasi: audit, peristiwa outbox, idempotensi, transaksi; dicatat di tabel §10 dokumen arsitektur.
- UI hanya komponen shadcn-vue, berbahasa Indonesia, nama produk dari `APP_NAME`; tiap halaman punya `guide` dan `tour`, serta keadaan memuat/kosong/galat/tanpa izin.
- Tanggal bisnis lewat `tenancy::today()`; tampilan cap waktu lewat pembantu `resources/js/shared/lib/format.ts`.
- Data kandidat tidak masuk tabel karyawan sebelum konversi berhasil (A4).
- Jangan jalankan perintah git. Server dev pengguna (`laravel dev`) tidak dimatikan dan `.env` tidak diubah. Setelah tes, database dan role uji bersih terhadap `/private/tmp/claude-501/s/534870705337/scratchpad/db_baseline.txt` dan `role_baseline.txt`.

## Tinjauan fokus

- Requisition yang disetujui lalu diubah jumlahnya: tidak boleh melewati jumlah yang sudah dipekerjakan. Tes menolak.
- Pengaju yang juga penyetuju: tidak boleh menyetujui permintaannya sendiri.
- Dua pengiriman yang sama (klik ganda): satu requisition, satu permintaan persetujuan.
- Rentang gaji terbalik (min > maks), nol, atau negatif: ditolak dengan pesan Indonesia.
- Requisition milik tenant lain atau orang lain (bagi pemegang `ats.request` saja): 404, bukan 403.

## Fase A1 — Requisition dan kendali headcount

### Tugas 1: Kerangka domain, izin, dokumen arsitektur

**Berkas:** ubah `docs/04_Architecture/Domain_Modular_Architecture.md` (§3, §4, peta kepemilikan, §10: baris mutasi A1); ubah `src/shared/auth/access.rs` (izin `ats.request`, `ats.recruit`, `ats.evaluate`, `ats.manage`, `onboarding.work`; `permission::ALL` jadi 31 butir; `company_wide` mengikuti aturan yang ada; peran bawaan diputuskan pelaksana dan alasannya ditulis di spec: usul `hr_manager` mendapat semuanya kecuali `ats.evaluate` dan `onboarding.work`, `hr_officer` mendapat `ats.recruit`, `employee` tidak mendapat apa pun); ubah hitungan izin di `src/testing/shell_tests.rs` dan `src/shared/auth/tests/access_tests.rs`; isi `src/domains/ats/mod.rs` (deklarasi modul).

**Antarmuka.** Menghasilkan: konstanta `permission::ATS_REQUEST`, `ATS_RECRUIT`, `ATS_EVALUATE`, `ATS_MANAGE`, `ONBOARDING_WORK`.

- [ ] Perbarui dokumen arsitektur, jalankan `cargo test architecture` untuk melihat apa yang kini diwajibkan.
- [ ] Tambah izin dan perbarui hitungan di dua berkas tes; jalankan `cargo test access shell` sampai hijau.

### Tugas 2: Migrasi dan entitas

**Berkas:** buat `database/tenant/2026_12_16_140000_create_ats_requisitions.rs`; ubah `src/shared/tenancy/runtime.rs` (`NEWEST_MIGRATION`); buat `src/domains/ats/domain/requisition.rs`, `errors.rs`, `events.rs`; `infrastructure/records.rs`, `mappers.rs`.

Tabel `ats_requisitions`: `id`, `tenant_id`, `number` (unik per tenant, format `REQ-<tahun>-<urut 4 digit>`), `title`, `department_id` (nullable, tanpa kunci asing), `position_title`, `headcount` (>0), `hired_count` (default 0), `reason` (`new_position|replacement|expansion|other`), `reason_note`, `salary_min`, `salary_max` (rupiah bulat, kotor bulanan), `target_date`, `status`, `requested_by_sub`, `requested_by_employee_id`, `approval_request_id` (nullable), `decided_by_sub`, `decided_at`, `decision_note`, `opened_at`, `closed_at`, `close_reason`, `created_at`, `updated_at`. Indeks: `(tenant_id, status)`, unik `(tenant_id, number)`.

**Antarmuka.** Menghasilkan: `enum RequisitionStatus { Draft, Pending, Approved, Open, OnHold, Filled, Closed, Cancelled, Rejected }`; `struct Requisition`; `enum RequisitionRefusal` (pesan Indonesia).

- [ ] Tulis migrasi, naikkan `NEWEST_MIGRATION`, dan buktikan skema lewat tes repositori di Tugas 4.
- [ ] Definisikan entitas dan `RequisitionRefusal` (rentang gaji, jumlah, status tak sah, di atas jumlah dipekerjakan, mengajukan dan menyetujui orang sama).

### Tugas 3: Aturan murni dan tesnya

**Berkas:** buat `src/domains/ats/domain/policies.rs`, `src/domains/ats/tests/policy_tests.rs`.

**Antarmuka.** Menghasilkan: `fn next_status(from: RequisitionStatus, action: Action) -> Result<RequisitionStatus, RequisitionRefusal>`; `fn validate_range(min: i64, max: i64) -> Result<(), RequisitionRefusal>`; `fn can_change_headcount(new: u32, hired: u32) -> Result<(), RequisitionRefusal>`; `fn numbered(year: i32, sequence: u32) -> String`.

- [ ] Tes tabel: setiap pasangan (status, aksi) sah dan tidak sah (`Draft→Pending` saat diajukan; `Pending→Approved|Rejected`; `Approved→Open`; `Open↔OnHold`; `Open→Filled` otomatis saat `hired_count == headcount`; `Open|OnHold→Closed`; `Draft|Pending→Cancelled`; selebihnya ditolak); rentang gaji `min>max`, `0`, negatif; ubah jumlah di bawah `hired_count` ditolak; `numbered(2026, 7) == "REQ-2026-0007"`.
- [ ] Jalankan `cargo test policy_tests` lalu implementasikan sampai hijau.

### Tugas 4: Repositori, port, dan layanan

**Berkas:** buat `src/domains/ats/application/ports.rs` (port `Journal`, `Approvals` ke domain `approvals`, `Clock`), `commands.rs`, `services/manage_requisitions.rs`, `domain/repositories.rs` (`RequisitionRepository`), `infrastructure/postgres_requisition_repository.rs`, `tenant_journal.rs`, `tests/repository_tests.rs`, `tests/service_tests.rs`.

**Pelajari lebih dulu** cara `cash_advance` mendaftarkan permintaan ke `approvals` (`src/domains/cash_advance/application/services/request_cash_advance.rs`, `ports.rs`) dan tiru. Bila menambah `Subject::Requisition` di `approvals/domain/request.rs` terlalu mengganggu (layar, laporan, konfigurasi rantai), pakai persetujuan sederhana di `ats` (diajukan oleh pemegang `ats.request`, diputuskan pemegang `ats.manage` yang bukan pengaju, dengan catatan) dan tulis alasannya di spec §Fase A1.

**Antarmuka.** Menghasilkan: `create_draft`, `update_draft`, `submit`, `decide(approve: bool, note)`, `open`, `hold`, `resume`, `close(reason)`, `cancel`, `change_headcount(new)`, `list(filter, scope)`, `show(id, scope)`; tiap pemanggilan mutasi menerima kunci idempotensi; setiap mutasi menulis audit (`ats.requisition_*`) dan peristiwa luar (`hrms.ats.requisition_*.v1`) dalam satu transaksi.

- [ ] Tes layanan: alur lengkap draf→diajukan→disetujui→dibuka→ditutup; klik ganda satu permintaan persetujuan; pengaju tidak menyetujui sendiri; ubah jumlah di bawah dipekerjakan ditolak; audit dan outbox tertulis.
- [ ] Tes repositori: isolasi tenant (id yang sama di dua tenant), nomor berurutan tanpa celah saat serentak.
- [ ] Implementasikan sampai hijau.

### Tugas 5: Penghantaran HTTP dan rute

**Berkas:** isi `delivery/http/handlers.rs` (`requisitions`, `requisition_decisions`, `requisition_status`), `requests.rs` (validasi Indonesia, angka bulat memakai `invalid` berbahasa Indonesia), `responses.rs`; ubah `src/routes/web.rs`; buat `src/domains/ats/tests/flow_tests.rs`.

**Rute:** `GET /ats/requisitions`, `GET /ats/requisitions/{id}`, `POST /ats/requisitions`, `PUT /ats/requisitions/{id}`, `POST /ats/requisitions/{id}/submission`, `POST /ats/requisition-decisions/{id}`, `POST /ats/requisition-status/{id}`. Pemegang `ats.request` hanya melihat dan mengubah miliknya (404 untuk milik orang lain); `ats.manage` dan `ats.recruit` melihat semua.

- [ ] Tes alur HTTP: 401 tanpa masuk, 403 tanpa izin, 404 milik orang lain dan tenant lain, galat validasi berbahasa Indonesia, alur lengkap.

### Tugas 6: Antarmuka web

**Berkas:** buat di `resources/js/domains/ats/`: `pages/ats/Requisitions.vue` (daftar dengan filter status, keadaan kosong/memuat/galat/tanpa izin), `Requisition.vue` (rincian, kotak persetujuan, tombol aksi sesuai status), `components/RequisitionForm.vue`, `schemas/requisition.ts`, `api/requisitions.ts`, `types/requisition.ts`, `labels.ts`, `index.ts`; entri satu baris di `resources/js/pages/ats/`; sidebar di `resources/js/shared/components/layout/AppLayout.vue`; `pages.test.ts`.

- [ ] Tes komponen/skema/label untuk status, rentang gaji, dan keadaan halaman; `npm test`, `npm run types:check`, `npm run check` hijau.
- [ ] Hanya komponen shadcn-vue; `guide` dan `tour` (langkah menunjuk elemen `data-tour`).

### Tugas 7: Dokumentasi, migrasi dev, uji peramban, gerbang

- [ ] README Task 008: status `PARTIAL_RUNTIME`, bagian "Yang sudah ada" untuk A1, "Belum ada" untuk sisanya, panduan recruiter/manajer.
- [ ] Spec: bagian "Fase A1: yang dibangun" (keputusan, penyimpangan).
- [ ] `cargo run -- tenants:migrate` di SSO-AUTH, bukti `hrms.migrations` sebelum/sesudah dan tabel ada.
- [ ] Uji peramban Chromium (Playwright di scratchpad) pada tenant uji `e2e-` yang dihapus sesudahnya: alur lengkap, izin, 375 px, tanpa kontrol native, tanpa galat konsol; lihat tangkapan layar.
- [ ] Gerbang: `cargo clippy --all-targets`, `cargo fmt --check`, `cargo test` penuh setelah perubahan terakhir, `npm run types:check`, `npm test`, `npm run check`, `npm run build`, bukti database dan role bersih.

## Fase A2 — Kandidat dan pipeline

Dikerjakan dalam dua bagian berurutan (A2a lalu A2b), masing-masing berakhir dengan perangkat lunak yang bisa dipakai dan lolos gerbang A1 Tugas 7 (migrasi dev, uji peramban, gerbang akhir, dokumen). Pola yang ditiru: hasil A1 di `src/domains/ats` (`application/services/manage_requisitions.rs`), impor karyawan (`src/domains/employees/application/services/import_employees.rs`), berkas lewat `shared/files/vault.rs` dan `spreadsheet.rs` (`safe_cell`, `read_table`).

### A2a — Kandidat, persetujuan data, CV, impor

**Migrasi** (`database/tenant/`, setelah `2026_12_16_140100`):
- `ats_candidates`: `tenant_id`, `full_name`, `email` (terenkripsi, nullable), `email_hash`, `phone` (terenkripsi, nullable), `phone_hash`, `birth_date` (nullable), `source` (`referral|job_board|agency|walk_in|career_event|internal|other`), `source_note`, `cv_path`, `cv_name`, `cv_sha256`, `status` (`active|hired|rejected|withdrawn|anonymized`), `talent_pool` (bool), `closed_on` (nullable; awal jam retensi), `client_key`, cap waktu. Indeks `(tenant_id, email_hash)`, `(tenant_id, phone_hash)`, `(tenant_id, status)`.
- `ats_consents`: `tenant_id`, `candidate_id`, `text_version`, `method` (`written|email|verbal|uploaded_form`), `obtained_on`, `expires_on`, `evidence_path` (nullable), `recorded_by_sub`, cap waktu.

**Aturan murni** (`domain/policies.rs`, tes tabel lebih dulu): `fn normalize_email(raw: &str) -> Option<String>` (huruf kecil, spasi dibuang, harus satu `@` dan domain bertitik); `fn normalize_phone(raw: &str) -> Option<String>` (`0812…`, `+62 812-…`, `62812…` menjadi `62812…`; kurang dari 9 atau lebih dari 15 digit ditolak); `fn duplicate_of(new, existing) -> Option<Match>` (`Email`, `Phone`, `NameAndBirth`); `fn consent_covers(consent, today) -> bool`; masa berlaku persetujuan bawaan 12 bulan.

**Layanan dan HTTP** (izin `ats.recruit`; semua mutasi diaudit, beroutbox, idempoten): buat/ubah kandidat; unggah, ganti, dan unduh CV (pdf/docx, maks 5 MB, isi diperiksa bukan hanya ekstensi; unduhan diaudit); catat persetujuan baru; tandai talent pool; gabungkan duplikat (pilih yang dipertahankan; riwayat persetujuan digabung; tidak pernah diam-diam); daftar dengan pencarian nama/email/telepon persis lewat hash, filter sumber/status/talent pool; impor CSV/XLSX dengan pratinjau (baris baru, duplikat, galat) lalu konfirmasi, dengan cara dan tanggal persetujuan diisi untuk seluruh berkas.

**Antarmuka:** `pages/ats/Candidates.vue`, `Candidate.vue`, `CandidateImport.vue`, formulir, sidebar, `guide`/`tour`, keadaan memuat/kosong/galat/tanpa izin.

**Tinjauan fokus A2a:** email berbeda huruf besar/kecil dan nomor `0812` vs `+62812` terdeteksi duplikat; klik ganda unggah/simpan satu catatan; CV bernama `.pdf` berisi HTML ditolak; sel impor diawali `=` tidak menjadi rumus saat diekspor atau ditampilkan; kandidat tanpa email maupun telepon ditolak.

### A2b — Pipeline, wawancara, skor, talent pool

**Migrasi:** `ats_stages` (salinan per requisition: `requisition_id`, `name`, `position`, `kind` = `active|hired|rejected`), `ats_applications` (`candidate_id`, `requisition_id`, `stage_id`, `status`, unik `(tenant_id, candidate_id, requisition_id)`), `ats_stage_history` (`application_id`, `from_stage_name`, `to_stage_id`, `to_stage_name`, `by_sub`, `reason`, `at`), `ats_interviews` (`application_id`, `starts_at`, `ends_at`, `place`, `note`), `ats_interviewers` (`interview_id`, `employee_id`), `ats_scorecards` (`application_id`, `interview_id`, `evaluator_employee_id`, `criteria` JSON berbobot, `note` terenkripsi, `submitted_at`).

**Aturan:** tahap bawaan disalin saat requisition dibuka: Applied, Screening, HR Interview, User Interview, Technical Test, Offering, Hired, Rejected; tahap boleh diganti nama, ditambah, diurutkan ulang, tidak dihapus selama berisi kandidat; pindah ke Rejected wajib alasan; pindah ke Hired ditolak bila jumlah pada tahap Hired sudah sama dengan `headcount` (`register_hire` dipanggil oleh konversi di A4, bukan di sini); kandidat tanpa persetujuan yang berlaku tidak bisa dimasukkan atau dipindahkan. `fn weighted_score(criteria) -> u32`; `fn visible_scores(viewer, scorecards) -> Vec<Scorecard>`: evaluator tidak melihat skor orang lain sebelum menyerahkan miliknya.

**Akses:** `ats.recruit` mengelola pipeline; `ats.evaluate` hanya lamaran tempat ia ditugaskan mewawancarai (selain itu 404), tanpa melihat kontak kandidat; penugasan membunyikan lonceng; recruiter diberi tahu bila pewawancara yang dipilih belum punya `ats.evaluate`.

**Antarmuka:** papan pipeline per requisition (kolom per tahap; pindah lewat menu pada kartu yang dapat dipakai dengan papan ketik, bukan hanya seret), rincian lamaran dengan riwayat, penjadwalan wawancara dengan unduhan `.ics`, formulir scorecard, halaman "Wawancara saya", talent pool dengan "lamarkan ke requisition lain".

**Tinjauan fokus A2b:** dua recruiter memindahkan kartu yang sama bersamaan (yang kedua mendapat pesan, bukan menimpa); requisition ditahan atau ditutup menolak lamaran dan perpindahan; pewawancara yang juga recruiter tetap tunduk penyembunyian skor sampai menyerahkan miliknya; `.ics` dengan koma atau baris baru di tempat/nama di-escape; zona waktu jadwal mengikuti zona tenant.

**Tambahan setelah A2a selesai:**
- Requisition yang sudah dibuka sebelum migrasi A2b (termasuk di tenant dev) juga harus mendapat tahap bawaan, tepat sekali.
- Penggabungan kandidat (A2a) harus ikut memindahkan lamaran, riwayat, wawancara, dan skor. Bila kedua catatan melamar requisition yang sama, penggabungan tidak boleh gagal dengan galat database dan tidak boleh membuang skor diam-diam.
- `ats_candidates.status` dan `closed_on` mulai diisi di A2b: kandidat yang seluruh lamarannya ditolak atau mundur menjadi `rejected`/`withdrawn` dengan `closed_on = tenancy::today()` (awal jam retensi, §6a); dilamarkan lagi mengembalikannya ke `active` dan mengosongkan `closed_on`. Mundur dicatat oleh staf, dengan alasan opsional.

## Fase A3 — Offer

**Gerbang pengujian (perintah pengguna 2026-12-16, menggantikan gerbang penuh):** tidak ada `cargo test` atau `npm test` tanpa filter. Hanya tes untuk berkas yang diubah: `cargo test <filter modul>`, `npx vitest related --run <berkas>`. Clippy, fmt, typecheck, `npm run check`, build, dan uji peramban tetap dijalankan.

**Migrasi:** `ats_offers`: `tenant_id`, `application_id`, `version`, `status`, `job_title`, `salary` (rupiah bulanan kotor per orang; penyimpanan mengikuti konvensi gaji di `payroll`), `start_date`, `expires_on`, `template_id`, `letter` (terenkripsi), `provider`, `provider_reference`, `response_reason`, `created_by_sub`, `sent_by_sub`, `sent_at`, `responded_at`, `reminded_on`, `client_key`. Unik `(tenant_id, application_id, version)`; paling banyak satu offer yang belum berakhir per lamaran.

**Status:** `draft` → (`pending_approval` → `approved`, hanya bila gaji > `salary_max`; ditolak kembali ke `draft` dengan alasan) → `sent` → `accepted` | `declined` | `expired` | `withdrawn` | `no_response`. Draf dengan gaji ≤ maksimum dikirim langsung. Mengubah offer yang sudah disetujui atau terkirim berarti versi baru; versi lama menjadi `withdrawn`.

**Aturan:**
- Membuat dan mengirim offer: lamaran aktif, requisition `open`, persetujuan data kandidat berlaku.
- Persetujuan kedua lewat `approvals` (`Subject::Offer`), rantai yang sama dengan requisition; pengaju tidak memutuskan miliknya; tanpa setujui-otomatis; tidak ditawarkan API bearer.
- Kirim ditolak bila jumlah offer `accepted` (dihitung bersama yang sudah dipekerjakan, tanpa hitung ganda) sudah sama dengan `headcount`; diperingatkan bila `sent` + `accepted` sudah mencapainya.
- Jawaban dicatat staf. `declined` dan `no_response` wajib alasan. `accepted` ditolak bila sudah lewat `expires_on`, walau job belum berjalan. Menerima offer tidak memindahkan lamaran ke Hired (A4).
- Lamaran ditolak atau mundur menarik offer yang masih hidup. Penggabungan kandidat memindahkan offer; anonimisasi mengosongkan `letter`.

**Surat:** templat dari `employees` (tambah isian `{{salary}}` dan `{{offer_expires_on}}` di `PLACEHOLDERS`/`LetterValues`, ekspor `fill`; surat karyawan yang memintanya melapor "nilai kurang"). Isi surat dibekukan saat dikirim; `SignatureProvider::send` menyimpan referensi di `ats_offers` (bukan di `signature_requests`, karena kandidat bukan karyawan). PDF lewat `shared/files/pdf.rs`, diunduh HR dan diteruskan sendiri; HRMS tidak mengirim surel ke kandidat. Unduhan diaudit.

**Penjadwal:** perintah `ats:offers-due` harian (pola `#[schedule::tasks]`): `sent` yang lewat `expires_on` menjadi `expired`; pengingat lonceng sekali, 2 hari sebelumnya, ke pengirim offer.

**Akses:** `ats.recruit`/`ats.manage`. Evaluator tidak melihat offer atau gaji. Outbox dan audit tidak memuat nama, kontak, atau gaji.

**Antarmuka:** kartu offer pada halaman lamaran (buat, pratinjau surat, ajukan, kirim, catat jawaban, riwayat versi), keputusan dari Kotak persetujuan, `guide`/`tour`.

**Tinjauan fokus A3:** gaji tepat sama dengan maksimum tidak perlu persetujuan, satu rupiah di atasnya perlu; klik ganda kirim hanya satu pengiriman; dua offer hidup untuk satu lamaran ditolak; kedaluwarsa memakai tanggal zona tenant; templat yang meminta nilai yang tidak ada (mis. NIK) menolak dengan menyebut namanya.

## Fase A4 — Konversi dan onboarding

Gerbang pengujian sama dengan A3 (hanya tes untuk berkas yang diubah).

**Keputusan status calon karyawan (spec §6):** sebelum menulis kode, daftar semua kueri dan layar yang membaca status karyawan (absensi, cuti, payroll, analitik, laporan, penagihan kursi bila ada). Bila `Inactive` + tanggal bergabung di masa depan tidak membuat calon ikut terhitung atau digaji sebelum mulai, pakai itu; bila ikut terhitung, tambahkan status tersendiri dan perbaiki setiap kueri terdampak. Tulis daftarnya di spec.

**Konversi** (`ats.manage`, dari lamaran pada tahap berjenis Hired):
- Syarat: persetujuan data berlaku, requisition tidak batal, kursi tersedia (`register_hire` dalam transaksi yang sama). Offer `accepted` mengisi awal gaji, tanggal mulai, dan jabatan; tanpa offer diterima, HR diberi peringatan dan harus menegaskan.
- Cek duplikat karyawan (NIK, email, telepon) lewat antarmuka publik `employees`. Duplikat ditolak dengan tautan; HR boleh menautkan ke karyawan yang sudah ada tanpa menimpa datanya. Tidak pernah menimpa diam-diam.
- Karyawan dibuat lewat layanan `create_employee` milik `employees` dengan validator yang sama; formulir konversi hanya meminta yang diwajibkan. Pemetaan bidang dicatat di audit.
- Gaji: hanya setelah HR menegaskan, diajukan lewat antarmuka publik `payroll` berlaku mulai tanggal mulai; bila tidak bisa, menjadi tugas onboarding berisi nilainya.
- CV boleh dipindahkan menjadi dokumen karyawan (pilihan HR). Catatan kandidat menjadi minimal: kontak dan CV yang tidak dipindahkan dikosongkan, `closed_on` diisi.
- Atomik: gagal di tengah tidak meninggalkan karyawan, hitungan hire, atau tugas setengah jadi. Klik ganda satu karyawan.

**Onboarding:** `ats_onboarding_templates` (+ butir: judul, kelompok HR/IT/GA/karyawan/atasan, tenggat relatif tanggal mulai, ketergantungan, wajib bukti), `ats_onboarding_tasks`. Satu templat bawaan berisi email, laptop, kartu akses, dokumen, orientasi, dan "Lengkapi data karyawan"; templat per departemen boleh menggantikan. Ketergantungan melingkar ditolak; tugas tidak bisa diselesaikan sebelum prasyaratnya. Pemilik tugas seorang karyawan (penanggung jawab IT/GA dipilih di templat; atasan dan karyawan baru diturunkan); `onboarding.work` hanya melihat tugasnya sendiri. Bukti lewat vault. Lonceng saat ditugaskan; perintah harian mengingatkan yang jatuh tempo dan menaikkan yang terlambat ke `ats.manage`.

**Hari pertama:** papan kesiapan per karyawan baru (email, laptop, kartu akses, dokumen, orientasi); aktivasi karyawan oleh HR atau otomatis pada tanggal mulai; undangan SSO lewat layanan akses `employees`, hanya setelah memenuhi syarat dan HR menekan undang.

**Tinjauan fokus A4:** dua konversi bersamaan pada kursi terakhir; tanggal mulai sudah lewat; kandidat tanpa email; karyawan baru belum punya akun (tugasnya dikerjakan HR); karyawan lama yang direkrut lagi.

## Fase A5 — Laporan, retensi, penutupan celah

- Halaman laporan (`ats.manage`; `ats.recruit` untuk funnel): time-to-hire, funnel dan drop-off per tahap, konversi dan biaya per sumber (biaya dicatat recruiter), umur pipeline, penerimaan offer, onboarding terlambat, kesiapan hari pertama. CSV `safe_cell`, unduhan diaudit, tanpa data pribadi yang tidak perlu.
- **Koreksi A4:** konversi tidak lagi menghapus CV yang tidak dipindahkan. CV (dan bukti persetujuan) kandidat yang dipekerjakan disimpan sampai masa simpan habis, dihitung dari tanggal konversi, lalu dihapus oleh `ats:retention` (spec §6a butir 4). Sesuaikan teks di layar konversi, tes, dan bagian "Fase A4: yang dibangun" butir 8.
- Catatan kanal publikasi per requisition (kanal, tautan, tanggal) — tanpa mengirim apa pun ke luar.
- Retensi: pencabutan persetujuan dan permintaan penghapusan dicatat staf; masa simpan per tenant (bawaan 12 bulan) dan mode anonimkan/hapus; job harian `ats:retention`. Anonimisasi mencakup kontak, CV, bukti, catatan lamaran dan scorecard, surat offer, catatan persetujuan dan lonceng yang memuat nama atau gaji.
- Celah: ubah jadwal wawancara; pengingat scorecard; CV tanpa kontak opsional untuk pewawancara; menutup/membatalkan requisition menawarkan penutupan lamaran dan offer hidup; webhook penyedia tanda tangan untuk offer lewat jalur bertanda tangan yang ada; tes tanda tangan karyawan memakai `storage::fake`.
- Uji peramban seluruh alur dari requisition sampai tugas onboarding selesai; README, panduan, spec, dan checklist arsitektur diisi jujur.
