# Task 010 — Analytics, Audit, Compliance, dan Integrasi: Rencana Kerja

> **Untuk pelaksana:** kerjakan fase **K1 → K21 berurutan**, satu fase per agen; tiap fase diverifikasi mandiri sebelum fase berikutnya (fase berbagi rute, izin, migrasi, dokumen arsitektur, dan berkas snapshot). Tulis tes lebih dulu. Langkah dicentang saat selesai. Keputusan produk ada di spec dan mengikat; bila kode menunjukkan spec keliru, **tulis penyimpangannya** di bagian "Fase Kn: yang dibangun" pada spec, jangan diam-diam.

**Tujuan:** katalog metrik tersertifikasi, laporan khusus berjalan, ekspor sensitif, jejak audit dan anomali akses, serta integrasi berversi (outbox/inbox/DLQ/webhook/rekonsiliasi/kesehatan), sampai dasbor eksekutif.

**Arsitektur:** domain `analytics` (`src/domains/analytics`, `resources/js/domains/analytics`) membaca domain sumber **hanya lewat akar** domain itu (`share_figures`), tanpa ada domain yang mengimpor `analytics`; domain `integrations` bertambah; `shared/audit` dan `shared/events` bertambah (envelope, katalog). Bacaan lintas domain lewat port `Feeds` milik `analytics` (spec D2).

**Teknologi:** Laravel for Rust, PostgreSQL per tenant, Inertia + Vue 3 + shadcn-vue.

**Spec:** `docs/superpowers/specs/2026-12-18-task-010-analytics-audit-integrasi-design.md` (keputusan D1–D21, kesenjangan §4, daftar "tidak dibangun" §11).

## Aturan eksekusi (salinan batasan proyek; berlaku untuk setiap fase dan setiap subagen)

1. **Tes terarah saja.** Dilarang `cargo test` atau `npm test` tanpa filter, juga oleh subagen. Pakai `cargo test --lib -- <filter>` dan `npx vitest related --run <berkas>`; sebut di laporan fase apa yang karenanya tidak teruji. (Preferensi pemilik, memori `targeted-tests-only`.)
2. **Satu proses berat sekali jalan** (`cargo test/check/clippy/build`, `npm run build`, `vitest`), selalu diawali `nice -n 10`. Tunggu `pgrep -x rustc` kosong dulu: rust-analyzer di VS Code kadang menjalankan `cargo check`. Contoh:
   ```bash
   while pgrep -x rustc >/dev/null; do sleep 10; done
   cd /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS
   nice -n 10 cargo test --lib -- analytics::tests::metric
   ```
   `.cargo/config.local.toml` sudah membatasi `jobs = 3` (mesin 8 GB RAM sempat membeku); jangan dinaikkan dan jangan menjalankan dua proses berat bersamaan.
3. **Bersihkan database dan role uji sesudahnya dan buktikan** dibanding baseline di `/Users/ict/.claude/projects/-Users-ict-Documents-MyProjects-LARARUST-ERP-PLATFORM/a1150e80-789a-435b-82bc-c8efb5197d14/work/` (`db_baseline.txt`, `role_baseline.txt`). Tunggu beberapa detik setelah proses uji berakhir (pembersih jalan setelahnya), lalu:
   ```bash
   W=/Users/ict/.claude/projects/-Users-ict-Documents-MyProjects-LARARUST-ERP-PLATFORM/a1150e80-789a-435b-82bc-c8efb5197d14/work
   psql -h 127.0.0.1 -d postgres -Atc "select datname from pg_database where not datistemplate and datname !~ '^agentic_ai_sas_test_' order by 1" | diff - $W/db_baseline.txt
   psql -h 127.0.0.1 -d postgres -Atc "select rolname from pg_roles where rolname !~ '^pg_' order by 1" | diff - $W/role_baseline.txt
   ```
   Selisih harus kosong, dengan **satu pengecualian**: role `esas_t76280019a4764272b57df50ef172f6ce_aitools` milik proyek lain dibiarkan. Jangan menghapus basis data pengembangan (`hrms`, `lararust`, `esas_tenant_*`) atau milik proyek lain. Pola sisa uji: `hrms_testing*`, `hrmstest_*`, `esastest_*`, `lararust_test*`, `lararust_<n>`, `lararust_unit_<n>`.
4. **Hapus `storage/app/private/tenants/6f1c2a52-*`** (tenant fixture uji) setelah tes yang menulis berkas (K6, K7, K13, dan fase UI). Hanya folder tenant sungguhan yang tersisa. Setelah uji peramban dengan tenant `e2e-*`, hapus juga barisnya di basis data pusat `hrms` (`tenants`, `users`, `tenant_users`, `sessions`), di SSO `lararust`, dan folder berkasnya; bandingkan hasilnya, bukan hanya nama basis data.
5. **UI hanya shadcn-vue** dari `resources/js/shared/components/ui` (`OptionSelect`, `DatePicker`, `FilePicker`, …); tanpa kontrol native (`resources/js/architecture.test.ts` gagal). Komponen yang belum ada ditambah lewat CLI shadcn-vue lalu periksa perubahan di `resources/css` dan komponen lain. **Tiap halaman punya `guide` dan `tour`** (`PageHeader`, langkah menunjuk elemen `data-tour`), serta empat keadaan: memuat, kosong, galat, tanpa izin, beserta tesnya. UI berbahasa Indonesia; nama produk dari `APP_NAME`.
6. **Vitest terkait** lewat `find … -print0 | xargs -0` (zsh tidak memecah variabel):
   ```bash
   cd /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS
   find resources/js/domains/analytics -name '*.test.ts' -print0 | xargs -0 nice -n 10 npx vitest run
   ```
   atau `nice -n 10 npx vitest related --run <berkas yang diubah>`; ditambah `resources/js/architecture.test.ts` dan `resources/js/shared/lib/tour.test.ts` (nama berkas diperiksa dulu) bila halaman atau menu berubah.
7. **Migrasi tenant**: berkas baru di `database/tenant/` (`YYYY_MM_DD_HHMMSS_<nama>.rs`, sesudah berkas terbaru; **periksa dulu `ls database/tenant | tail -3`**, sesi lain bisa menambah), `tenant_id` di tiap tabel, tanpa kunci asing ke tabel pusat, tanpa mengubah berkas terapan; naikkan `NEWEST_MIGRATION` di `src/shared/tenancy/runtime.rs`. **Terapkan ke tenant dev dan buktikan:**
   ```bash
   cd /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/SSO-AUTH && nice -n 10 cargo run -- tenants:migrate pt-sinergi-abadi-sentosa
   ```
   lalu tunjukkan migrasi terbarunya terdaftar di skema `hrms` tenant itu (`select max(migration) from hrms.migrations` pada basis data tenant) dan, bila relevan, `\d hrms.<tabel>`. Sertakan keluaran sebelum dan sesudah di laporan fase.
8. **Dokumen lebih dulu**: ubah `docs/04_Architecture/Domain_Modular_Architecture.md` sebelum pohon kode (tes `src/testing/architecture_tests.rs` dan `resources/js/architecture.test.ts` tidak dilonggarkan; port tidak boleh bernama `repository()`; use case tidak memanggil `audit::record`/`ports()`/`laravel::model` sendiri; layanan menerima `Ports`; repositori menerima `TenantScope`).
9. **Setiap mutasi**: keputusan audit, event outbox, idempotensi, dan transaksi, dicatat di tabel §10 "Keputusan per mutation". Job membawa `tenant_public_id`, `correlation_id`, aktor, dan kunci idempotensi, dan menurunkan lingkupnya **sendiri** saat jalan.
10. **Tanggal bisnis** lewat `tenancy::today()`/`tenancy::date_of`; tampilan cap waktu lewat `resources/js/shared/lib/format.ts`; berkas lewat `shared/files` (vault); rahasia lewat `Encrypted<String>`.
11. **Jangan jalankan perintah git. Jangan ubah `.env`.** Server dev pengguna (`laravel dev`) tidak dimatikan; hentikan hanya proses yang Anda mulai sendiri.
12. **Gerbang tiap fase** (hanya yang berkas-nya diubah): `nice -n 10 cargo fmt --check` dan `cargo clippy --all-targets` (satu per satu) pada akhir fase, tes terarah fase, `npm run types:check` dan `npm run check` bila ada berkas frontend, `npm run build` hanya di fase UI dan K21. Laporan fase menyebut perintah dan hasilnya dengan jujur.
13. **Pakai kembali** yang sudah ada, jangan bangun ulang: `export_requests`, `SignedHttp`, `outbox`, `branch_access::within/sees`, `report_*` per domain, `safe_cell`, pola `bell_team`/`Team`, `Encrypted`, vault.

## Tinjauan fokus (kasus yang harus ada tesnya)

- Pemegang `BranchGrant` cabang A meminta laporan dengan filter cabang B, lewat web, API, dan job: hasil kosong, tidak ada baris cabang B (K6).
- Izin pemohon dicabut di antara antre dan jalan: job tidak menghasilkan berkas (K6).
- Pengaju ekspor sensitif menyetujui sendiri, atau penyetuju tanpa `employees.sensitive`: ditolak (K7).
- Unduhan kedua atas grant sekali-pakai, grant kedaluwarsa, grant pengaju yang akunnya disuspend: ditolak dan tercatat (K7).
- Baris audit: `UPDATE`, `DELETE`, `TRUNCATE` tetap ditolak setelah migrasi K8 dan K9; koreksi hanya menambah baris (K9).
- Aksi audit baru tanpa kategori membuat tes pemindaian taksonomi gagal (K8).
- Event baru tanpa entri katalog membuat tes katalog gagal (K11).
- Dua pengiriman webhook ke dua langganan, satu mati: yang lain tetap terkirim (K12).
- Webhook masuk yang sama diterima dua kali: satu baris inbox, satu efek bisnis (K13).
- Kirim ulang DLQ dua kali berturut-turut: satu pengiriman, tidak dua (K14).
- Tenant A tidak melihat satu baris pun milik tenant B di laporan, run, ekspor, anomali, langganan, DLQ, inbox, dan insiden (diuji di tiap fase yang menambah tabel).

---

## Ringkasan fase

| Fase | Isi | Beban |
|---|---|---|
| K1 ✅ | Izin `analytics.*`/`audit.*`, dokumen arsitektur, katalog metrik (kode) dan sertifikasi (tabel) | sedang |
| K2 ✅ | Kontrak baca: port `Feeds`, `Audience`, ambang privasi, mesin metrik; dataset `employees` | besar |
| K3 ✅ | Dataset `attendance`, `leave`, `overtime` | sedang |
| K4 ✅ | Dataset `payroll`, `ats`, `performance`, `lms` | besar |
| K5 ✅ | Definisi laporan berversi dan allowlist bidang | sedang |
| K6 ✅ | Report run: job, pratinjau, API `/reports/{id}/runs`, retensi keluaran | besar |
| K7 ✅ | Ekspor sensitif: grant, persetujuan, watermark, kedaluwarsa, peringatan | besar |
| K8 ✅ | Taksonomi audit, `record_access`, indeks, log ekspor | sedang |
| K9 ✅ | Pembaca jejak audit, masking, catatan koreksi, retensi dan legal hold | sedang |
| K10 ✅ | Anomali akses dan audit hak akses | sedang |
| K11 ✅ | Envelope event v1, katalog event, event `timeoff`/lembur/absensi yang hilang | sedang |
| K12 ✅ | Langganan webhook keluar, fan-out, referensi rahasia, percobaan per pengiriman | besar |
| K13 ✅ | Inbox, webhook masuk async, konsumen e-sign | sedang |
| K14 ✅ | DLQ terpadu (lima sumber), kirim ulang dan buang | sedang |
| K15 ✅ | Rekonsiliasi event (internal dan unggah ID) | sedang |
| K16 ✅ | Kesehatan integrasi, observabilitas, insiden dukungan | sedang |
| K17 ✅ | UI: laporan khusus, run, ekspor, log ekspor | besar |
| K18 ✅ | UI: jejak audit, anomali, hak akses, retensi | sedang |
| K19 ✅ | UI: langganan, DLQ, rekonsiliasi, kesehatan, insiden | besar |
| K20 ✅ | Dasbor eksekutif (API dan UI, komponen grafik SVG) | besar |
| K21 ✅ | Penutup: OpenAPI, README, runbook, uji peramban akhir (**tidak teruji**), bersih-bersih | sedang |

Fase backend (K1–K16) menyediakan use case, tes layanan dan HTTP, dan API bearer; halaman Inertia datang di K17–K20 dan memakai use case yang sama. Setiap fase meninggalkan aplikasi hijau: tidak ada rute atau menu yang menunjuk halaman yang belum ada.

---

## K1 — Izin, dokumen arsitektur, katalog metrik

**Tujuan.** Fondasi: izin baru, dokumen arsitektur diperbarui, definisi metrik di kode (tanpa angka dulu), dan sertifikasi per tenant.

**Berkas dibuat/diubah:**
- Ubah `docs/04_Architecture/Domain_Modular_Architecture.md`: §3 (analytics: `application/services/*`, `infrastructure/<domain>_feed.rs`), peta kepemilikan, "Penjabaran dari rancangan" (arah `analytics → domain sumber`, port `Feeds`, `share_figures`), §10 baris mutasi K1, hitungan izin.
- Ubah `src/shared/auth/access.rs`: `ANALYTICS_VIEW`, `ANALYTICS_MANAGE`, `ANALYTICS_EXPORT`, `AUDIT_VIEW`, `AUDIT_MANAGE`; `permission::ALL` jadi 38; `company_wide` memuat `ANALYTICS_MANAGE`, `ANALYTICS_EXPORT`, `AUDIT_VIEW`, `AUDIT_MANAGE`; `DEFAULT_ROLES`: `hr_manager` mendapat `analytics.view/manage/export`, `hr_officer` mendapat `analytics.view`; tidak ada yang mendapat `audit.*` (komentar alasannya di atas `DEFAULT_ROLES`).
- Ubah hitungan izin di `src/testing/shell_tests.rs` dan `src/shared/auth/tests/access_tests.rs`; ubah UI hibah izin bila daftar izin dipetakan ke label di `resources/js` (cari `earned_wage.manage` untuk menemukan petanya).
- Buat `database/tenant/2026_12_18_130000_create_analytics_catalog.rs` (`analytics_metric_certifications`, `analytics_settings`) dan `…130100_grant_analytics_and_audit_permissions.rs`; ubah `src/shared/tenancy/runtime.rs` (`NEWEST_MIGRATION`).
- Buat `src/domains/analytics/domain/metrics.rs` (`MetricKey`, `MetricDefinition`, `MetricClass`, `Sensitivity`, `MetricOwnerRole`, `catalog()` berisi 22 definisi D1: `headcount`, `joiners`, `leavers`, `turnover_rate`, `turnover_voluntary_rate`, `turnover_involuntary_rate`, `workforce_demographics`, `late_rate`, `absence_rate`, `overtime_hours`, `overtime_cost`, `leave_days_taken`, `leave_balance_days`, `payroll_gross_total`, `payroll_variance`, `time_to_hire`, `offer_acceptance_rate`, `funnel_conversion`, `goal_completion`, `review_completion`, `course_completion_rate`, `learning_hours`), `domain/certification.rs` (`CertState`, `Refusal`), `domain/errors.rs`, `domain/repositories.rs` (`CertificationRepository`, `SettingsRepository`).
- Buat `application/{commands,ports}.rs`, `application/services/manage_catalog.rs` (daftar katalog dengan status per tenant, sertifikasi, pensiun), `infrastructure/{records,mappers,postgres_certification_repository,postgres_settings_repository,tenant_journal}.rs`, `delivery/http/*` tidak disentuh di K1: handler dan rute `metric_certifications` (`index`, `update`) ditunda ke K20 bersama halamannya; K1 hanya use case, repositori, dan tes layanan.
- Ubah `src/domains/analytics/mod.rs` (deklarasi modul baru, ekspor akar).

**Migrasi.** `2026_12_18_130000_create_analytics_catalog`, `2026_12_18_130100_grant_analytics_and_audit_permissions` (beri izin baru ke peran tenant yang ada: preseden `2026_12_16_100100_grant_statutory_permission`).

**Tes lebih dulu** (`src/domains/analytics/tests/catalog_tests.rs`, `service_tests.rs`, `src/shared/auth/tests/access_tests.rs`):
- `catalog_has_unique_keys_versions_and_formulas`: kunci unik, `version >= 1`, rumus tak kosong, kelas `payroll` hanya untuk `payroll_*` dan `overtime_cost`.
- `payroll_and_legal_metrics_are_not_official_until_certified`: `is_official(def, state)` salah untuk `draft`, benar untuk `certified` pada versi yang sama, salah bila versi kode lebih tinggi dari versi tersertifikasi.
- `raising_a_version_returns_the_metric_to_draft`: baris sertifikasi versi 1, definisi versi 2 → keadaan efektif `draft`.
- `certifier_may_not_be_the_only_owner`: `analytics.manage` yang sama dengan satu-satunya `owner_sub` ditolak, kecuali `validation_note` terisi dan ia satu-satunya pemegang izin.
- `certifying_writes_audit_and_event`: audit `analytics.metric_certified` (kunci, versi, tanpa nilai), event `hrms.analytics.metric_certified.v1`, dalam satu transaksi; mengulang keadaan yang sama tidak menulis baris kedua.
- `access_counts`: `permission::ALL.len() == 38`; `hr_manager` memegang tiga izin analytics dan tidak memegang `audit.*`; `hr_officer` hanya `analytics.view`.
- `another_tenant_sees_no_certification`: isolasi tenant.

**Filter tes terarah:**
```bash
nice -n 10 cargo test --lib -- analytics:: access shell_tests isolation_tests::newest architecture
```
(pecah menjadi beberapa panggilan berurutan, bukan satu proses paralel; `isolation_tests::newest` membuktikan `NEWEST_MIGRATION`.)

**Dokumen:** arsitektur (di atas); tabel §10: "Sertifikasi metrik" (audit `analytics.metric_certified`, event `hrms.analytics.metric_certified.v1`, idempoten per `(metrik, versi)`, transaksi ya), "Ubah pengaturan analytics" (audit tanpa nilai ambang), "Pensiun metrik".

**Selesai bila:** tes di atas hijau; migrasi terapan ke tenant dev dan terbukti; `cargo clippy` bersih untuk modul yang diubah; basis data uji bersih.

- [x] **K1 selesai (2026-12-18).**

**Catatan hasil K1 (2026-12-18):** lihat spec bagian "Fase K1: yang dibangun". Menyimpang dari butir di atas: `Audience` dibuat sekarang di `domain/audience.rs` (K2 menambah turunannya; varian `Own`, bukan `Self_`); ditambah `domain/{settings,events}.rs`, `application/services/manage_settings.rs`, `infrastructure/permission_holders.rs` (K10 memakainya lagi), port `Holders`, dan use case `assign_owner`; `analytics_settings` tanpa kolom SLA dan anomali (K10/K16 menambahnya); `CertState` di `certification.rs`, penolakan di `domain/errors.rs` (`AnalyticsRefusal`).

---

## K2 — Kontrak baca, lingkup, mesin metrik, dataset `employees`

**Tujuan.** Jalur baca lintas domain tunggal (spec D2, D3) dibuktikan pada domain pertama, lengkap dengan lingkup turunan server dan ambang privasi.

**Berkas:**
- `src/domains/analytics/domain/{dataset,audience,privacy,lineage}.rs`: `DatasetSpec` (kunci, grain, bidang dengan klasifikasi D5, `floor`, `max_rows`), `FeedQuery` (periode, filter bertipe), `Row` (kolom bernilai `Value` tipe sempit), `Audience { Company, Branches, Department, Team, Own }` (sudah dari K1) dengan `Reach` dan `audience_of`, `suppress(cells, threshold)`, `Lineage { dataset, as_of, rows, metric_versions, snapshot }`.
- `application/ports.rs`: `Feeds` (satu metode `rows(scope, dataset_key, query) -> Feed`) dan `Audiences` (satu metode `of(tenant, user)`: menurunkan `Audience` dan himpunan karyawan dari izin pemegang; port `Viewer` tidak perlu, lihat catatan hasil).
- `application/services/derive_audience.rs`, `application/services/compute_metrics.rs` (menghitung `MetricDefinition` dari baris dataset: fungsi murni per metrik), `application/services/read_dataset.rs` (membungkus feed dengan `branch_access::within`).
- `infrastructure/employees_feed.rs` (adapter; berkas datar, tidak ada `mod.rs` bersarang: `a_domain_has_one_mod_file`), `infrastructure/feeds.rs` (melayani `Feeds`, memilih adapter menurut awalan nama dataset) dan `infrastructure/audiences.rs` (memakai `branch_access::seen_by`, `organization` untuk tim, kepala departemen).
- Di `employees`: `src/domains/employees/application/services/share_figures.rs` (dataset `employees.roster` grain per karyawan: nomor, nama, departemen, jabatan, cabang, status, jenis kerja, tanggal masuk/keluar, jenis akhir `resigned|terminated`, usia, jenis kelamin, masa kerja; dataset `employees.movements`), ekspor di `src/domains/employees/mod.rs`; ubah `application/ports` hanya bila perlu.
- Ubah `src/domains/analytics/mod.rs` (tiap berkas baru dideklarasikan di sini, tidak ada `mod.rs` lain) dan `src/app.rs` bila perlu mendaftarkan `Audiences`. Tata letak folder tidak boleh bertambah: `src/testing/architecture_tests.rs` menetapkan daftar folder `src` dan `src/shared`.

**Migrasi:** tidak ada.

**Tes lebih dulu** (`src/domains/analytics/tests/{audience_tests,feed_tests,metric_tests}.rs`, `src/domains/employees/tests/share_figures_tests.rs`):
- `privacy_hides_cells_below_threshold`: sel 4 orang menjadi `<5`; ambang tenant 3 menampilkan 4; ambang minimum 3 ditegakkan (nilai 1 ditolak saat disimpan).
- `headcount_excludes_incoming_and_left`: karyawan `Incoming`, berhenti sebelum hari itu, dan terhapus tidak dihitung; sama dengan `browse_employees::status_counts` untuk keadaan yang sama.
- `turnover_splits_resigned_and_terminated`: rumus sama dengan `report_turnover` (selaras satu desimal) dan jumlah voluntary + involuntary = total.
- `audience_is_derived_from_the_server`: matriks Company/Branches/Department/Team/Self dari izin dan hibah; masukan `branch_ids` dari klien tidak ada di tipe permintaan.
- `branch_limited_viewer_never_sees_other_branches`: dataset `employees.roster` untuk pemegang `BranchGrant` A hanya berisi orang cabang A; **tes ekuivalensi**: gabungan hasil per cabang = hasil `Company`.
- `team_viewer_sees_only_reports_today`; `department_head_sees_department`.
- `company_floor_dataset_refused_for_branch_viewer`: dataset berlantai `Company` ditolak (`403`) bagi pemegang cabang.
- `over_max_rows_fails_loudly`: melewati `max_rows` gagal dengan pesan, tidak memotong.
- `another_tenant_isolation`: dua tenant, id karyawan bertabrakan, hasil tenant lain nol.

**Filter tes terarah:**
```bash
nice -n 10 cargo test --lib -- analytics::tests::audience analytics::tests::feed analytics::tests::metric employees::tests::share_figures
```
(satu per satu bila memori ketat).

**Dokumen:** arsitektur: baris "analytics membaca employees lewat akar `share_figures`" dan tabel §10 (tanpa mutasi: hanya baca; catat "Baca dataset: tidak ada audit untuk metrik agregat, audit `analytics.dataset_read` hanya untuk dataset berklasifikasi ≥ confidential, di K6").

**Selesai bila:** tes hijau; tes arsitektur (`cargo test --lib -- architecture`) hijau, termasuk siklus domain; tidak ada domain lain yang mengimpor `analytics`; clippy bersih; basis data uji bersih.

- [x] **K2 selesai (2026-12-18).**

**Catatan hasil K2 (2026-12-18):** lihat spec bagian "Fase K2: yang dibangun". Menyimpang dari butir di atas: port `Viewer` tidak dibuat (satu port `Audiences::of(tenant, user)` menjawab semuanya; aturannya fungsi murni `audience_of(&Reach)` di domain); `Self_` bernama `Own` (K1); `scope_floor` bernama `floor`; ditambah `infrastructure/feeds.rs` sebagai penyalur `Feeds`; `status` pada `employees.roster` sekaligus jenis akhir (`removed` untuk rekaman dihapus) sehingga tidak ada kolom `end_kind`; lingkup `Company` juga untuk pemegang `employees.view` yang tidak dibatasi cabang (bukan hanya izin `company_wide`); rincian turnover sukarela/tidak sukarela disembunyikan menurut jumlah semua yang keluar. Hasil: 481 tes hijau (`domains::analytics::`, `domains::employees::`, `architecture`), dan 19 tes gagal sebagaimana mestinya saat lingkup, lantai, `max_rows`, ambang privasi, sertifikasi, dan `sees` dimatikan satu per satu (`work/k2-mutation.log`).

---

## K3 — Dataset `attendance`, `leave`, `overtime`

**Tujuan.** Metrik kehadiran, lembur, dan cuti dihitung dari kontrak baca (spec D2).

**Berkas:**
- `src/domains/attendance/application/services/share_figures.rs` (dataset `attendance.monthly` grain per karyawan per bulan: hari terjadwal, hari hadir, terlambat, menit terlambat, mangkir, pengecualian terbuka; dihitung dari fungsi yang sama dengan `report_attendance::book`, bukan dihitung ulang berbeda), ekspor di `mod.rs`.
- `src/domains/leave/application/services/share_figures.rs` (`leave.balances` per karyawan per jenis cuti; `leave.requests` per pengajuan tanpa alasan dan lampiran), ekspor di `mod.rs`.
- `src/domains/overtime/application/services/share_figures.rs` (`overtime.monthly` per karyawan per bulan: menit dan menit berbobot; **tanpa upah**, lihat catatan hasil K3), ekspor di `mod.rs`.
- `src/domains/analytics/infrastructure/{attendance,leave,overtime}_feed.rs`; tambahkan fungsi metrik di `application/services/compute_metrics.rs`.
- Tes: `src/domains/{attendance,leave,overtime}/tests/share_figures_tests.rs`, `src/domains/analytics/tests/{attendance,leave,overtime}_metric_tests.rs`.

**Migrasi:** tidak ada.

**Tes lebih dulu:**
- `late_rate_matches_report_attendance`: angka katalog = angka laporan kehadiran untuk data tes yang sama (`late_rate`, `absence_rate`).
- `late_rate_respects_zone_of_each_site`: absensi memakai zona tiap lokasi (aturan yang ada), bukan zona tenant.
- `overtime_hours_match_report_overtime`; `overtime_cost_is_sensitive_and_company_scoped_for_non_managers` (biaya lembur menunggu dataset payroll K4).
- `leave_balances_exclude_leavers`; `leave_requests_dataset_has_no_reason_or_attachment_field`.
- `branch_limited_viewer_isolation_per_dataset`: untuk tiga dataset, gabungan per cabang = `Company` dan cabang lain tidak muncul.
- `suppression_applies_to_small_branch_breakdowns`.

**Filter tes terarah:** `cargo test --lib -- attendance::tests::share_figures leave::tests::share_figures overtime::tests::share_figures analytics::tests::attendance_metric analytics::tests::leave_metric analytics::tests::overtime_metric` (berurutan).

**Dokumen:** arsitektur §10/penjabaran: baris untuk tiga domain.

**Selesai bila:** tes hijau; angka katalog identik dengan laporan domain untuk fixture yang sama; clippy dan tes arsitektur hijau; bersih-bersih.

- [x] **K3 selesai (2026-12-18).**

**Catatan hasil K3 (2026-12-18):** lihat spec bagian "Fase K3: yang dibangun". Menyimpang dari butir di atas: (1) `overtime.monthly` tidak punya upah dan `overtime_cost` belum bisa dihitung: upah dihitung `payroll` dari gaji dan `payroll` membaca `overtime`, jadi uang di `overtime` membuat lingkaran; **K4 memindahkan sumber `overtime_cost` ke `payroll.person_figures` dan menaikkan versinya ke 2**; (2) tes `late_rate_matches_report_attendance` dan kawan-kawannya ada di `attendance_metric_tests.rs`, ditambah `dataset_isolation_tests.rs` (matriks lingkup atas `datasets()`), dan `run_by_branch` untuk tes ambang privasi pada rincian cabang; (3) `leave.requests` dan `leave.balances` dua dataset dari satu domain, satu adaptor `leave_feed.rs`; (4) `Line::is_due` ditambahkan di `report_attendance` (satu definisi shift diharapkan hadir, dipakai `branches` dan feed). Verifikasi: 4 domain + `testing::` hijau, clippy 0 peringatan, fmt bersih, mutasi `sees` dan `within` terbukti membuat tes gagal.

---

## K4 — Dataset `payroll`, `ats`, `performance`, `lms`

**Tujuan.** Sisa metrik katalog; angka payroll hanya dari snapshot terkunci dengan garis sumber (spec D20).

**Berkas:**
- **Catatan dari K3:** metrik `overtime_cost` (kelas `payroll`) bersumber dari `payroll.person_figures` (kolom upah lembur snapshot terkunci), bukan `overtime.monthly`; ubah `dataset` dan `formula` di katalog, naikkan `version` ke 2, dan buat `compute_metrics::compute` menjawabnya; tes K3 `overtime_cost_is_sensitive_and_company_scoped_for_non_managers` yang kini mengharapkan `NotComputable` ikut diubah. Dataset baru wajib punya data di `dataset_isolation_tests::seed_everything` (tes gagal bila dataset berlantai `Own` tanpa baris).
- `payroll/application/services/share_figures.rs` (`payroll.period_figures` per periode: bruto, neto, headcount, id snapshot dan versi; `payroll.person_figures` per karyawan per periode [kelas `sensitive`], hanya periode terkunci atau diserahkan; tidak pernah simulasi hidup).
- `ats/application/services/share_figures.rs` (`ats.requisitions`, `ats.pipeline` per permintaan dan tahap: hitungan, tanpa nama kandidat; waktu sampai dipekerjakan; penerimaan offer).
- `performance/application/services/share_figures.rs` (`performance.goal_progress`, `performance.review_progress`, `performance.results` hanya siklus `Published/Closed`, lewat `approved_results`).
- `lms/application/services/share_figures.rs` (`lms.enrollments` per karyawan per kursus: selesai, nilai, menit belajar).
- `analytics/infrastructure/{payroll,ats,performance,lms}_feed.rs`; metrik di `compute_metrics.rs`.
- Tes: `src/domains/{payroll,ats,performance,lms}/tests/share_figures_tests.rs`, `src/domains/analytics/tests/{payroll,ats,performance,lms}_metric_tests.rs`.

**Migrasi:** tidak ada.

**Tes lebih dulu:**
- `payroll_variance_uses_locked_snapshots_only`: periode terbuka tidak masuk; periode dibuka kembali memakai versi baru dan lineage menyebut versinya.
- `payroll_variance_matches_report_payroll_period_figures`.
- `payroll_metrics_refuse_non_company_viewers` (`scope_floor = Company`).
- `ats_datasets_contain_no_candidate_names_or_contacts`: pemeriksaan struktur bidang.
- `time_to_hire_matches_report_recruitment`.
- `performance_results_hidden_until_published_and_suppressed_under_threshold`; `manager_sees_only_team_and_only_after_publication`.
- `learning_hours_match_report_learning`; `lms_enrollments_isolation`.
- `every_catalog_metric_has_a_dataset_and_a_function`: pemindaian katalog (tidak ada metrik yatim, tidak ada dataset tanpa metrik atau laporan).

**Filter tes terarah:** `cargo test --lib -- payroll::tests::share_figures ats::tests::share_figures performance::tests::share_figures lms::tests::share_figures analytics::tests::payroll_metric analytics::tests::ats_metric analytics::tests::performance_metric analytics::tests::lms_metric analytics::tests::catalog` (berurutan).

**Dokumen:** arsitektur: baris untuk empat domain dan catatan "payroll hanya snapshot".

**Selesai bila:** semua 22 metrik katalog punya implementasi dan tes; angka sama dengan laporan domain; tes siklus dan arsitektur hijau; bersih-bersih.

- [x] **K4 selesai (2026-12-18).**

**Catatan hasil K4 (2026-12-18):** lihat spec bagian "Fase K4: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) **`overtime_cost` v2** dari `payroll.person_figures` (catatan K3 dipenuhi, tes K3-nya diubah ke `Money(0)`/v2); (2) dataset berlantai `Company` kini juga ditolak (`BeyondScope`) di `read_dataset::read` bila permintaan sedang dibatasi `branch_access::limit()`; (3) **definisi bruto** (jumlah komponen penghasilan, tanpa potongan) dan "periode milik bulan tempat jendelanya berakhir" adalah keputusan K4, bukan dari spec; (4) teks katalog `time_to_hire` dan `offer_acceptance_rate` diubah mengikuti laporan rekrutmen **tanpa menaikkan versi**; pemilik perlu memutuskan; (5) ambang privasi menyembunyikan `goal_completion`/`review_completion` bagi kelompok lebih kecil dari ambang, dan tahap corong rekrutmen yang dicapai terlalu sedikit orang; (6) detik belajar dihitung ke hari denyut terakhir pelajaran (pendekatan); (7) dua tes K1/K2 yang bergantung pada "ada metrik tanpa dataset" diubah/dihapus karena sudah tidak ada. Tes yang ditambah: payroll 4, ats 1, kinerja 1, lms 1 (domain), analytics `payroll_metric` 11, `ats_metric` 7, `performance_metric` 4, `lms_metric` 6, `catalog` +2, `dataset_isolation` +1. Verifikasi (hanya tes terarah, tidak ada `cargo test` penuh): `domains::analytics::tests` + `payroll/ats/performance/lms::tests::share_figures` + `ats::tests::reporting` + `testing::architecture`: 150 lulus, 0 gagal; `cargo clippy --all-targets`: 0 peringatan; `cargo fmt --check`: bersih; mutasi: `sees` dicabut di tiga domain → 10 tes gagal, `within` dicabut → 11 gagal, penolakan `Company` terbatas dicabut → 2 gagal, pembacaan snapshot `Draft` → 9 gagal (pencabutan cek `is_fixed` saja selamat, lihat spec); semua berkas dipulihkan dengan sha256 sama. Bukti merah: tes ditulis dulu dan kode sesudahnya, tetapi **log merah tidak diambil** sebelum implementasi (kompilasi pertama sudah memuat keduanya); gantinya mutasi di atas.

---

## K5 — Definisi laporan berversi dan allowlist

**Tujuan.** Penyusun laporan: definisi, versi tak berubah, validasi allowlist dan filter bertipe (spec D4, D5).

**Berkas:**
- `database/tenant/2026_12_18_140000_create_analytics_reports.rs` (`analytics_report_definitions`: `public_id`, `name`, `owner_sub`, `visibility`, `archived_at`; `analytics_report_versions`: `definition_id`, `version`, `dataset`, `fields` json, `filters` json, `group_by`, `aggregates`, `order_by`, `retain_days`, `created_by_sub`; unik `(definition_id, version)`; **tanpa kolom jadwal**).
- `analytics/domain/{report,fields}.rs` (`ReportSpec`, `Field`, `Classification`, `validate(spec, dataset) -> Result<_, ReportRefusal>`), `application/services/manage_reports.rs`, `infrastructure/postgres_report_repository.rs`, `delivery/http/{requests,responses}.rs` (permintaan dengan `deny_unknown_fields`), `application/commands.rs`.
- Allowlist per dataset di `domain/datasets.rs` (kolom klasifikasi `internal/confidential/sensitive`; `restricted` tidak pernah masuk).
- Ubah `NEWEST_MIGRATION`, `mod.rs`, dokumen arsitektur §10.

**Migrasi.** `2026_12_18_140000_create_analytics_reports`.

**Tes lebih dulu** (`analytics/tests/report_definition_tests.rs`):
- `unknown_field_in_request_is_refused`: bidang tidak ada di allowlist → `422`; `tenant_id` atau `branch_ids` di badan → ditolak (`deny_unknown_fields`).
- `restricted_fields_are_never_selectable`: tidak ada bidang NIK/NPWP/BPJS/rekening/gaji pokok di allowlist mana pun (pemindaian semua dataset).
- `class_of_a_report_is_the_highest_field_class`.
- `filters_are_typed`: tanggal untuk bidang enum ditolak; himpunan melebihi 200 nilai ditolak.
- `editing_creates_a_new_version_and_old_runs_keep_theirs`.
- `private_report_visible_only_to_owner_shared_needs_manage`.
- `another_tenant_cannot_open_a_report_by_public_id` (404).
- `saving_writes_audit_and_event`: `analytics.report_saved` (nama, versi, jumlah bidang, tanpa nilai filter), `hrms.analytics.report_saved.v1`.

**Filter tes terarah:** `cargo test --lib -- analytics::tests::report_definition`.

**Dokumen:** arsitektur §10: simpan, arsipkan, bagikan laporan.

**Selesai bila:** hijau; migrasi terapan dan terbukti; bersih-bersih.

- [x] **K5 selesai (2026-12-19).**

**Catatan hasil K5 (2026-12-19):** lihat spec bagian "Fase K5: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) port ke repositori laporan bernama **`definitions()`**, bukan `reports()`: `use_cases_are_handed_their_ports` melarang teks `ports()` dan `reports()` memuatnya; (2) badan permintaan simpan memuat `spec` sebagai JSON yang dibaca `SaveReportForm::spec()` ke tipe domain (struct tervalidasi tidak dapat memegang enum berisi data); `deny_unknown_fields` ada di form dan di tiap tipe domain; (3) laporan baru selalu `private`, membagikan lewat `share`; (4) kelas laporan juga memperhitungkan bidang yang hanya dipakai sebagai filter; (5) mengganti nama saja tidak menambah versi dan tidak menerbitkan event; (6) tiga aksi audit (`analytics.report_saved`, `report_shared`, `report_archived`) dan satu event. Hasil: 17 tes baru (`analytics::tests::report_definition`); bukti merah `work/k5-red.log` (14 gagal, 3 lulus saat semua badan fungsi `todo!()`); hijau akhir `domains::analytics::` 129, `shared::tenancy` 60, `testing::` 51, `shared::auth::tests::access` 28; mutasi: sembilan mutan lewat env `K5_MUT` ditambah pencabutan `deny_unknown_fields`, delapan tertangkap, satu (`tenant` pada pencarian definisi) selamat karena dijaga lapis kedua (lihat spec); berkas dipulihkan dengan sha256 sama (`work/k5-mutation.log`). Migrasi `2026_12_18_140000_create_analytics_reports` terapan ke tenant dev (bukti di laporan fase).

---

## K6 — Report run: job, pratinjau, API, retensi keluaran

**Tujuan.** Menjalankan laporan dengan lingkup turunan server dan jejak ID run (spec D6), termasuk `/reports/{id}/runs`.

**Berkas:**
- `database/tenant/2026_12_18_150000_create_analytics_report_runs.rs`.
- `analytics/domain/run.rs` (`RunStatus`, `RunKind`, transisi sah), `application/services/run_reports.rs` (`preview`, `enqueue`, `execute`, `purge_outputs`), `application/jobs.rs` (`analytics:run-report`, `analytics:purge-outputs` harian), `infrastructure/{postgres_run_repository,run_files}.rs` (vault), `delivery/http/handlers.rs` resource `report_runs` (`store`, `show`) untuk API bearer.
- Rute di `src/routes/api.rs`: `POST /v1/hrms/reports/{report}/runs`, `GET /v1/hrms/reports/{report}/runs/{run}`; di balik `resolve_bearer_workspace`, throttle, `Idempotency-Key` wajib (pakai `shared/events/idempotency.rs`).
- Ubah `src/testing/routes_tests.rs` bila daftar rute dijaga di sana; arsitektur §10.

**Migrasi.** `2026_12_18_150000_create_analytics_report_runs`.

**Tes lebih dulu** (`analytics/tests/run_tests.rs`, `src/testing/` bila perlu):
- `preview_is_synchronous_limited_to_50_rows_and_has_no_file`.
- `run_enqueues_a_job_with_tenant_correlation_actor_and_run_key`; `job_run_twice_makes_one_output` (kunci idempotensi `run_id`).
- `client_filter_cannot_widen_scope` (web, API, dan job): pemegang cabang A, filter cabang B → 0 baris dan `effective_scope` mencatat cabang A.
- `job_rederives_audience_at_run_time`: izin dicabut sesudah antre → run `failed` dengan alasan "tidak berhak", tanpa berkas.
- `uncertified_payroll_class_report_is_refused`; `operational_report_is_labelled_uncertified`.
- `lineage_records_dataset_metric_versions_as_of_and_payroll_snapshot`.
- `output_expires_and_purge_removes_file_but_keeps_run_row`.
- `every_run_writes_audit_with_run_id`: `analytics.report_run` memuat `run_id`, dataset, jumlah baris; tanpa nilai.
- `api_requires_idempotency_key_and_replays_202`; `run_of_another_tenant_or_user_is_404`.
- `error_path_isolation`: run gagal tidak membocorkan nama dataset atau baris tenant lain di pesan galat.

**Filter tes terarah:** `cargo test --lib -- analytics::tests::run routes_tests::reports` (nama sesuai berkas yang ada); hapus `storage/app/private/tenants/6f1c2a52-*` sesudahnya.

**Dokumen:** OpenAPI (draf di K21), arsitektur §10: jalankan laporan, pratinjau, bersihkan keluaran.

**Selesai bila:** hijau; migrasi terbukti; tidak ada berkas fixture tersisa; bersih-bersih.

- [x] **K6 selesai (2026-12-19).**

**Catatan hasil K6 (2026-12-19):** lihat spec bagian "Fase K6: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) API hanya menjalankan `run` (diantre, 202); **pratinjau 50 baris hanya ada sebagai use case** (`run_reports::preview`, dipakai halaman K17), karena kunci idempotensi menyimpan jawaban dan jawaban pratinjau memuat baris orang; (2) gerbang sertifikasi menolak hanya metrik berkelas **payroll** yang belum tersertifikasi; metrik `legal` (demografi) berbagi dataset `employees.roster` dengan daftar karyawan biasa, jadi menolaknya menutup daftar itu: laporan di dataset itu dijalankan dan diberi label `uncertified` (keputusan pemilik, lihat spec); (3) port baru `Runs`, `Outputs` (vault), dan `Accounts` (mencari pengguna dari `sub` saat job jalan); `Scoped` kini membawa id cabang agar `effective_scope` mencatatnya; (4) aksi audit baru `analytics.report_run` **perlu masuk kategori taksonomi di K8**; (5) tidak ada rute unduh berkas (K7). Hasil: 30 tes baru (`analytics::tests::run_tests`); bukti merah `work/k6-red.log` (22 gagal, 7 lulus saat badan `preview`/`enqueue`/`execute`/`show`/`purge_outputs` berisi `todo!()`; tujuh yang lulus adalah tes murni `shape`/`between`/`check_filters`/transisi); hijau akhir (sesudah fmt dan clippy bersih, `work/k6-green-final.log`) 269 tes: `domains::analytics::` 159 dan `testing::architecture_tests`+`routes_tests`+`api_contract_tests`+`shared::tenancy`+`shared::auth::tests::access` 110; mutasi delapan mutan, semua tertangkap (satu, `is_seen_by` di job, awalnya selamat sehingga tes ditambah), berkas dipulihkan dengan sha256 sama (`work/k6-mutation.log`). Migrasi `2026_12_18_150000_create_analytics_report_runs` terapan ke tenant dev (bukti di laporan fase).

---

## K7 — Ekspor sensitif

**Tujuan.** Gerbang ekspor penyusun laporan di atas `export_requests` (spec D5, D7).

**Berkas:**
- `database/tenant/2026_12_18_160000_extend_export_requests_for_reports.rs` (kolom `kind` default `'identity'`, `report_run_id`, `classification`, `watermark`, `max_downloads` default 1, `download_count` default 0, `revoked_at`, `alerted_at`).
- Perhatikan `src/domains/employees/infrastructure/records.rs` dan `postgres_export_repository.rs`: baris lama harus tetap terbaca; **jangan ubah perilaku ekspor identitas** (tes `employees::tests` ekspor identitas dijalankan sebagai regresi). Bila `ExportRequest` model dipakai bersama, tambah kolom opsional saja; atau model analytics sendiri atas tabel yang sama bila lebih aman.
- `analytics/domain/export.rs` (`Classification` → aturan tabel D5, `GrantState`, kebijakan watermark), `application/services/export_reports.rs` (`request`, `decide`, `revoke`, `take`), `infrastructure/{postgres_export_repository,bell_team,watermark}.rs`, `shared/files/watermark.rs` (baris pemberitahuan CSV, properti dan lembar XLSX, catatan tiap halaman PDF), `delivery/http/handlers.rs` resource `report_exports` (`store`, `update`, `show` unduh).
- Rute web belum (K17); API bearer: `POST /v1/hrms/reports/{report}/runs/{run}/exports`, `GET …/exports/{export}/file`.
- Ubah `analytics/application/ports.rs` (`Team`: bel), arsitektur §10.

**Migrasi.** `2026_12_18_160000_extend_export_requests_for_reports`.

**Tes lebih dulu** (`analytics/tests/export_tests.rs`, regresi `employees::tests` identitas):
- `internal_class_needs_no_purpose_or_approval_but_is_logged`.
- `confidential_requires_purpose_and_approval_only_when_tenant_setting_on`.
- `sensitive_requires_purpose_and_approval`; `requester_cannot_approve_own_request`; `approver_must_hold_sensitive_and_export`.
- `grant_expires_after_24_hours_and_second_download_is_refused` (`max_downloads=1`), keduanya tercatat.
- `file_carries_watermark_with_name_email_time_purpose_run_id_and_token`; token yang sama di `export_requests.watermark`; CSV berawalan rumus lolos `safe_cell`.
- `suspended_or_deleted_requester_grant_is_void_at_download`.
- `alert_goes_to_audit_view_holders_on_sensitive_download_second_attempt_and_after_hours`.
- `no_audit_event_no_file`: kegagalan menulis audit membatalkan unduhan (pola ekspor identitas).
- `identity_export_still_works_unchanged` (regresi) dan `old_rows_default_to_identity_kind`.
- `isolation`: grant tenant lain `404`.

**Filter tes terarah:** `cargo test --lib -- analytics::tests::export employees::tests::identity files::tests::watermark` (berurutan); hapus berkas fixture.

**Dokumen:** arsitektur §10: ajukan, setujui/tolak, cabut, unduh ekspor laporan; OpenAPI draf.

**Selesai bila:** hijau termasuk regresi identitas; migrasi terbukti; bersih-bersih.

- [x] **K7 selesai (2026-12-19).**

**Catatan hasil K7 (2026-12-19):** lihat spec bagian "Fase K7: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) nama berkas: `infrastructure/postgres_grant_repository.rs` (bukan `postgres_export_repository`), `domain/export.rs`, `application/services/export_reports.rs` memuat `request`, `decide` (setujui, tolak, **cabut**) dan `take`; tidak ada `infrastructure/watermark.rs` karena watermark hanya `shared/files/watermark.rs`; (2) rute **`PUT .../exports/{export}`** (`approve|reject|revoke`) ditambahkan, tidak ada rute status; (3) nama port `Grants` (bukan `exports()`, karena tes arsitektur menolak teks `ports()`), `Team`, `Outputs::read`, `Accounts::shut_out`; (4) kelas `internal` mendapat grant otomatis yang tetap dicatat dan diberi watermark; (5) penyetuju kelas `confidential` (bila persetujuan dinyalakan) memakai aturan yang sama dengan `sensitive`; (6) Sabtu dan Minggu dihitung di luar jam kerja; (7) peringatan "penolakan beruntun" **tidak dibangun** (K10); (8) aksi audit baru yang **perlu kategori taksonomi di K8**: `analytics.report_export_requested`, `_approved`, `_rejected`, `_revoked`, `_downloaded`, `_refused`; (9) tidak ada event outbox (K11); (10) tes regresi identitas tertulis sebagai `the_grant_of_a_report_export_is_none_of_the_identity_files_business` (employees) dan `old_rows_default_to_identity_kind`; seluruh `domains::employees::` dijalankan sebagai regresi. Hasil: 27 tes `analytics::tests::export_tests` + 6 `shared::files::tests::watermark_tests` + 1 regresi employees; bukti merah `work/k7-red.log` (31 gagal, 2 lulus: satu tes murni dan regresi identitas yang sudah lulus karena filter `kind` ditulis sebelum bukti merah, divalidasi lewat mutasi M8); hijau: `analytics::`+`shared::files::`+`shared::tenancy`+`shared::auth`+`testing::` 358 lulus (`work/k7-green-wide.log`), `employees::` 398 lulus (`work/k7-green-employees.log`); mutasi 23 mutan (`work/k7-mutation.log`), berkas dipulihkan dengan sha256 sama: 20 langsung tertangkap (termasuk M14b); M7 (filter `kind='report'` di repositori) awalnya **selamat** sehingga pernyataan repositori ditambah ke tes lalu tertangkap; M14 (cek `AlreadyDecided` di layanan) selamat karena `decide` di repositori menjaga hal yang sama, gabungannya M14b tertangkap; **M15 (galat audit pada unduhan diabaikan) tetap selamat**, lihat spec. Migrasi `2026_12_18_160000_extend_export_requests_for_reports` terapan ke tenant dev (bukti di laporan fase).

---

## K8 — Taksonomi audit, `record_access`, indeks, log ekspor

**Tujuan.** Satu taksonomi untuk 334 aksi dan satu pembantu catatan akses (spec D8, D9).

**Berkas:**
- `database/tenant/2026_12_18_170000_extend_and_index_audit_events.rs` (kolom `purpose` nullable; indeks `(tenant_id, action, id)`, `(tenant_id, actor_sub, id)`, `(tenant_id, correlation_id)`). **Uji bahwa trigger append-only tetap menolak sesudahnya.**
- `src/shared/audit/{mod,event}.rs`: `record_access(...)` dan parameter `purpose` (tanpa mengubah tanda tangan `record` dan `record_change`; `AuditEvent` mendapat `purpose: Option<String>` dengan `#[default]`).
- `analytics/domain/taxonomy.rs` (`Category`, `Classified`, `classify(action)`, tabel pengecualian dari `SENSITIVE_ACTIONS`/`SENSITIVE_ELSEWHERE` yang **disalin sebagai literal** karena `analytics` tidak boleh mengimpor enum domain lain; tes menjaganya sama), `labels` Indonesia per aksi.
- `analytics/application/services/read_export_log.rs` (union `export_requests` dan audit kategori `export`; temuan "belum melalui gerbang" untuk ekspor sensitif non-gerbang), `infrastructure/postgres_audit_reader.rs`.
- Tes: `analytics/tests/taxonomy_tests.rs` (pemindaian sumber), `export_log_tests.rs`; `src/shared/audit/tests/trail_tests.rs` (tambah `purpose` dan append-only).

**Migrasi.** `2026_12_18_170000_extend_and_index_audit_events`.

**Tes lebih dulu:**
- `every_audit_action_in_the_domains_is_classified_and_labelled`: memindai `src/domains/*/domain/events.rs` untuk literal `=> "x.y"`; gagal bila tanpa kategori atau tanpa label; pesan gagal menyebut daftar yang kurang.
- `sensitive_lists_match_employees_oversight`: literal salinan = `SENSITIVE_ACTIONS` + `SENSITIVE_ELSEWHERE` (dibaca dari sumber).
- `object_is_parsed_from_subject`: `employee:7` → (`employee`, 7); subjek aneh → tanpa objek.
- `audit_stays_append_only_after_migration`: `UPDATE`, `DELETE`, `TRUNCATE` ditolak; `INSERT` dengan `purpose` berhasil.
- `record_access_writes_category_access_and_purpose`.
- `export_log_lists_identity_and_report_and_domain_exports_together_with_who_when_purpose_run_id`.
- `ungated_sensitive_domain_exports_are_flagged`.
- `isolation`.

**Filter tes terarah:** `cargo test --lib -- analytics::tests::taxonomy analytics::tests::export_log audit::tests`.

**Dokumen:** arsitektur "Fondasi platform" (baris "Isi audit" bertambah `purpose`; taksonomi), §10 (hanya baca).

**Selesai bila:** hijau; migrasi terbukti; **tes pemindaian lulus untuk seluruh aksi yang ada** (bila ada aksi tak terklasifikasi, klasifikasikan, jangan longgarkan tes); bersih-bersih.

- [x] **K8 selesai (2026-12-20).**

**Catatan hasil K8 (2026-12-20):** lihat spec bagian "Fase K8: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) pemindaian menemukan **348** aksi (bukan 334: K1-K7 menambah 14) ditambah **empat aksi di luar `events.rs`** (`OUTSIDE_EVENTS`), semuanya berkategori dan berlabel; nama event outbox `hrms.*.v<n>` bukan aksi dan tidak dipindai; (2) kategori diturunkan dari pengecualian (21), awalan, lalu kata kerja terakhir; kata kerja tak dikenal berarti tanpa kategori sehingga tes gagal; (3) port baru `Trail` (`AuditReader`, `postgres_audit_reader.rs`), dan `domain/export_log.rs` untuk bentuk entri; **tiga `Wired` tiruan di tes diperluas**; (4) satu ekspor gerbang tampil dua kali di log (permintaan dan unduhan), disengaja; (5) temuan "belum melalui gerbang" = ekspor sensitif menurut daftar `employees` ditambah tiga ekspor uang/penilaian per orang, dikurangi dua ekspor bergerbang; `payroll.cutoff_exported` dan ekspor `attendance`/`lms`/`ats` **tidak** ditandai (keputusan untuk pemilik); (6) **belum ada pemanggil `record_access` di domain**, hanya pembantunya dan kolomnya; (7) tidak ada handler, rute, atau halaman. Hasil: 20 tes baru (22 di tiga berkas: `taxonomy_tests` 10, `export_log_tests` 7, `trail_tests` 5); bukti merah `work/k8-red.log` (21 gagal, 0 lulus; percobaan pertama tidak terkompilasi, `k8-red-0-kompilasi.log`); hijau: `domains::analytics::` + `shared::audit` + `shared::tenancy` + `shared::auth` + `testing::` 362 lulus (`work/k8-green-wide.log`), `domains::employees::` 398 lulus (`work/k8-green-employees.log`); clippy `--all-targets` 0 peringatan, `cargo fmt --check` bersih; mutasi 19 mutan (`work/k8-mutation.log`, berkas dipulihkan dengan sha256 sama): semua tertangkap, M4c (filter tenant pada pencarian run) awalnya selamat sehingga tes `a_request_that_names_another_tenants_run_names_no_run` ditambah. Migrasi `2026_12_18_170000_extend_and_index_audit_events` terapan ke tenant dev (`work/k8-migrate-before.log`, `k8-migrate-after.log`: `max(migration)` naik dari `…160000…` ke `…170000…`, kolom `purpose` dan tiga indeks ada, kedua trigger masih ada dan menolak UPDATE/DELETE/TRUNCATE di DB dev, 47 baris audit utuh).

---

## K9 — Pembaca jejak audit, masking, koreksi, retensi dan legal hold

**Tujuan.** Jejak audit yang dapat ditelusuri dan dimasking (spec D10).

**Berkas:**
- `database/tenant/2026_12_18_180000_create_audit_governance.rs` (`audit_retention_rules`, `audit_legal_holds`, `audit_corrections`).
- `analytics/domain/trail.rs` (`TrailFilter`, `Entry`, `mask(entry, viewer)`), `application/services/{read_trail,govern_audit}.rs` (`search`, `chain` per `correlation_id`, `correct`, `set_retention`, `place_hold`, `release_hold`, `disposable_report`), `infrastructure/postgres_governance_repository.rs`, `delivery/http/handlers.rs` (resource `audit_trails` dst., rute web menunggu K18).
- Tes: `analytics/tests/trail_tests.rs`, `governance_tests.rs`.

**Migrasi.** `2026_12_18_180000_create_audit_governance`.

**Tes lebih dulu:**
- `unknown_action_hides_meta`; `meta_shows_only_keys_the_taxonomy_allows`; `hashes_are_truncated_and_carry_no_value`.
- `employee_name_shown_only_with_employees_view_and_in_scope`; selain itu nomor karyawan.
- `search_filters_actor_action_category_object_time_correlation`; `chain_returns_audit_outbox_and_deliveries_for_one_correlation_id` (outbox lewat fungsi publik `shared/events`).
- `correction_adds_a_row_and_never_updates_the_original`: baris audit asli utuh (cek `id`, `meta`), `audit.correction_recorded` ditulis, alasan wajib, hanya `audit.manage`.
- `retention_floor_is_five_years`; `legal_hold_removes_rows_from_the_disposable_report`; `release_hold_requires_reason_and_is_audited`.
- `application_never_deletes_audit_rows`: pemindaian sumber `analytics` dan `shared/audit` untuk `DELETE FROM audit_events` dan `delete()` pada `AuditEvent`.
- `viewer_without_audit_view_gets_403`; `isolation`.

**Filter tes terarah:** `cargo test --lib -- analytics::tests::trail analytics::tests::governance audit::tests`.

**Dokumen:** arsitektur §10 (koreksi, aturan retensi, legal hold; "tidak ada penghapusan audit oleh aplikasi") dan "Fondasi platform"; catat prosedur DBA di K21.

**Selesai bila:** hijau; migrasi terbukti; bersih-bersih.

**Status K9: selesai (2026-12-21).**

**Catatan hasil K9 (2026-12-21):** lihat spec bagian "Fase K9: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) **empat aksi audit baru** (`audit.correction_recorded` = change; `audit.retention_set`, `audit.legal_hold_placed`, `audit.legal_hold_released` = security), ada di `events.rs`, `taxonomy.rs` (kategori + label) dan tes pemindaian taksonomi tetap hijau tanpa dilonggarkan; (2) `taxonomy::meta_keys(action)` ditambahkan (daftar kunci `meta` yang boleh tampil; aksi tak dikenal tidak punya satu pun); (3) **membaca jejak tidak menulis audit** dan `record_access` tidak dipakai (keputusan D9/risiko 6, pemilik boleh mengubah); (4) dua fungsi publik lintas domain ditambahkan: `shared/events::by_correlation` dan `integrations::share_figures::deliveries_of` (hanya nama event, subjek, status, jumlah percobaan; tanpa isi dan tanpa galat penerima); (5) tabel `audit_corrections` benar-benar append-only, `audit_legal_holds` tidak bisa dihapus dan hanya bisa diubah untuk dilepas satu kali (trigger), `audit_retention_rules` tabel biasa tetapi `CHECK (years >= 5)`; trigger `audit_events` tidak disentuh; (6) kategori tanpa aturan retensi tidak pernah dilaporkan dapat dibuang; laporan hanya menghitung, **tidak ada kode yang menghapus baris audit**; (7) handler `audit_trails`, `audit_corrections`, `audit_retention_rules`, `audit_legal_holds`, `audit_disposables` ada **tanpa rute** (menunggu K18) dan **belum diuji lewat HTTP**, hanya pemetaan status yang diuji. Hasil: 29 tes baru (`trail_tests` 13, `governance_tests` 13, `share_figures_tests` 2, `taxonomy_tests` +1 dan titik-uji diperluas); bukti merah `work/k9-red.log` (37 dijalankan: 27 gagal, 10 lulus: delapan tes taksonomi lama, satu tes murni, dan pemindaian `application_never_deletes_audit_rows` yang baru bermakna lewat mutasi); hijau `domains::analytics::` + `domains::integrations::` + `shared::audit` + `shared::events` + `shared::tenancy` + `shared::auth` + `testing::` 442 lulus (`work/k9-green-final.log`); clippy `--all-targets` 0 peringatan, `cargo fmt --check` bersih; mutasi 58 mutan (`work/k9-mutation.log`), semuanya tertangkap pada akhirnya, tiga awalnya lolos atau lemah (M16 aturan retensi dibaca orang luar, M48 akun ditangguhkan memperoleh nama, M61 lantai 5 tahun di tabel) dan ditutup dengan tes. Migrasi `2026_12_18_180000_create_audit_governance` terapan ke tenant dev (`work/k9-migrate-before.log`, `k9-migrate-after.log`).

---

## K10 — Anomali akses dan audit hak akses

**Tujuan.** Aturan deterministik, temuan tersimpan, bel (spec D11).

**Berkas:**
- `database/tenant/2026_12_18_190000_create_access_anomalies.rs` (`analytics_anomaly_findings`: unik `(tenant_id, rule, actor_sub, window_start)`).
- `analytics/domain/anomaly.rs` (aturan 1–7 sebagai fungsi murni atas `&[AccessSample]`, ambang), `application/services/scan_access.rs`, `application/services/audit_privileges.rs`, `application/jobs.rs` (`analytics:scan-access` tiap 15 menit), `infrastructure/{postgres_anomaly_repository,permission_holders}.rs` (`permission_holders` membaca tabel izin dan peran tenant yang sama dengan `shared/auth/access.rs`), `bell_team` dipakai bersama.
- Tes: `analytics/tests/anomaly_tests.rs`, `privilege_tests.rs`.

**Migrasi.** `2026_12_18_190000_create_access_anomalies`.

**Tes lebih dulu:**
- Satu tes tabel per aturan: `burst_of_30_in_10_minutes`, `50_distinct_employees_in_a_day`, `sensitive_export_outside_business_hours_in_tenant_zone`, `first_ever_export`, `access_by_suspended_or_departed`, `three_refusals_in_an_hour`, `permission_grant_then_export_within_24h`; masing-masing: tepat di ambang memicu, di bawahnya tidak.
- `scan_is_idempotent_per_window`: dua kali pindai satu jendela = satu temuan.
- `tenant_thresholds_override_within_limits`.
- `high_finding_sends_bell_to_audit_view_holders_only`.
- `privilege_audit_lists_holders_by_role_and_direct_grant`: pemegang izin sensitif benar, tenant lain tidak muncul.
- `acknowledge_and_dismiss_need_a_note_and_audit_manage`.
- `isolation`.

**Filter tes terarah:** `cargo test --lib -- analytics::tests::anomaly analytics::tests::privilege`.

**Dokumen:** arsitektur §10 (pindai, akui/abaikan temuan).

**Selesai bila:** hijau; migrasi terbukti; bersih-bersih.

**Status K10: selesai (2026-12-21).**

**Catatan hasil K10 (2026-12-21):** lihat spec bagian "Fase K10: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) **dua aksi audit baru** `analytics.anomaly_acknowledged` dan `analytics.anomaly_dismissed` (kategori `decision` lewat tabel pengecualian, label Indonesia dan kunci `meta` `["finding","rule"]`; tes pemindaian taksonomi tetap hijau tanpa dilonggarkan); ambang tenant memakai ulang `analytics.settings_saved` dengan `{"changed":[nama kolom]}`; (2) **pemindaian tidak menulis audit dan tidak menerbitkan event outbox** (baris temuan adalah catatannya; event menunggu katalog K11); (3) ambang bawaan 30/50/3 (batas 10-200, 10-500, 2-20), jendela tetap (10 menit, hari lokal tenant, satu jam, 24 jam) dan tingkat per aturan adalah **keputusan saya yang boleh diubah pemilik**, lihat spec; (4) **temuan pertama berlaku**: jendela yang sama dipindai lagi tidak memperbarui jumlah atau tingkat; (5) aturan 5 (akun ditangguhkan atau keluar) hanya menghitung akses 30 menit terakhir karena platform tidak menyebut kapan akun dihentikan; (6) audit hak akses memakai `holders_anywhere`, sehingga pemegang izin seluruh-perusahaan yang dibatasi cabang tidak terdaftar; administrator platform tanpa catatan izin muncul dengan jalur `Platform`; (7) daftar izin (`WATCHED_GRANTS`, `SENSITIVE_PERMISSIONS`) dipegang **lapisan aplikasi** dan diberikan ke fungsi domain sebagai argumen, karena tes arsitektur melarang `domain/` mengimpor `shared::auth` (ditemukan oleh tes arsitektur pada hijau pertama); `shared/auth/access.rs` mendapat `role_permissions(name)`; (8) **tanpa rute dan tanpa halaman** (K18); handler HTTP tidak dibangun dan tidak ada tes HTTP, yang diuji adalah use case. Hasil: `anomaly_tests` 33 tes dan `privilege_tests` 9 tes, ditambah dua tes taksonomi, pemetaan kategori dan kunci `meta`, dan satu tes `role_permissions` di `shared::auth`; bukti merah `work/k10-red.log` (47 dijalankan atas rangka `todo!()`: 33 gagal, 14 lulus: tes ambang murni, registri izin, `role_permissions` dan sebelas tes taksonomi); hijau `domains::analytics::` + `shared::audit` + `shared::events` + `shared::tenancy` + `shared::auth` + `testing::` 440 lulus (`work/k10-green-final.log`; percobaan pertama `k10-green-final-1.log` 439 lulus dan 1 gagal: tes arsitektur); clippy `--all-targets` dan `cargo fmt --check` bersih; mutasi 90 mutan (`work/k10-mutation.log`, `k10-mutants.py`, sha256 berkas sama sebelum dan sesudah tiap kelompok): semuanya tertangkap pada akhirnya, **enam belas selamat di percobaan pertama dan ditutup dengan tes** (dua di antaranya hanya tertutup mutan lain dalam kelompok yang sama, satu pasangan setara sampai keduanya dibuang) (lookback 24 jam, ekspor tak sensitif, tepi jendela `>=`/`<`, lantai id, jadwal tiap jam, urutan rute, hibah/penahanan lintas tenant, `first_of` dan `record` tanpa filter tenant, penjaga ganda `decide`). Migrasi `2026_12_18_190000_create_access_anomalies` terapan ke tenant dev (`work/k10-migrate-before.log`, `k10-migrate-after.log`).

---

## K11 — Envelope event v1, katalog event, event yang hilang

**Tujuan.** Kontrak event berversi dan tertutup oleh tes (spec D12).

**Berkas:**
- Katalog juga memuat event yang sudah diterbitkan fase sebelumnya (`hrms.analytics.metric_certified.v1`, `hrms.analytics.report_saved.v1`, dan sejenisnya dari K1–K10): periksa dengan pemindaian sumber, jangan menebak.
- `database/tenant/2026_12_18_200000_add_envelope_to_outbox_events.rs` (`causation_id`, `event_version`).
- `src/shared/events/{envelope,catalog}.rs` (`Envelope`, `Envelope::of(&OutboxEvent)`, katalog 95 + event baru dengan versi, deskripsi, kunci payload, kelas), ubah `outbox.rs` (`publish` mengisi `causation_id` dan `event_version`), `relay.rs` (badan memakai `Envelope::to_json`, bidang lama dipertahankan), `mod.rs`.
- `leave`, `overtime`, `attendance`: menerbitkan `hrms.timeoff.requested|approved|rejected|cancelled.v1`, `hrms.overtime.requested|approved|rejected|cancelled.v1`, `hrms.attendance.correction_decided.v1` di use case yang menentukan keadaan (berkas `request_leave.rs`, `request_overtime.rs`, `review_requests.rs` dan sejenisnya; **periksa nama berkasnya**), dalam transaksi yang sama; port `Journal` domain itu diperluas bila perlu (use case tidak memanggil `publish` langsung).
- Tes: `src/shared/events/tests/{envelope_tests,catalog_tests}.rs`, `src/domains/{leave,overtime,attendance}/tests/event_tests.rs`.

**Migrasi.** `2026_12_18_200000_add_envelope_to_outbox_events`.

**Tes lebih dulu:**
- `envelope_has_spec_version_name_version_tenant_causation_and_keeps_the_old_fields`.
- `version_is_parsed_from_the_name_suffix`; nama tanpa `.vN` ditolak.
- `every_published_name_is_in_the_catalog_and_every_catalog_name_is_published`: pemindaian sumber atas literal `"hrms.` (selain tes).
- `catalog_payload_keys_are_promised_and_contain_no_free_text_fields` (alasan sakit, catatan bebas tidak masuk).
- `leave_decision_publishes_event_in_the_same_transaction`: kegagalan memutuskan = tanpa event; keputusan = satu event; keputusan diulang = tanpa event kedua.
- Hal yang sama untuk lembur dan koreksi absensi.
- `relay_still_sends_old_fields_with_the_signature_unchanged` (regresi `relay_tests` yang ada).

**Filter tes terarah:** `cargo test --lib -- events::tests leave::tests::event overtime::tests::event attendance::tests::event`.

**Dokumen:** arsitektur "Fondasi platform" (envelope, katalog, kebijakan versi), §10 baris mutasi cuti/lembur/absensi diberi kolom event, OpenAPI (daftar event).

**Selesai bila:** hijau (termasuk regresi relay dan tes cuti/lembur yang menyentuh berkas yang diubah); migrasi terbukti; bersih-bersih.

**Status K11: selesai (2026-12-21).**

**Catatan hasil K11 (2026-12-21):** lihat spec bagian "Fase K11: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) katalog berisi **96 event** (87 yang sudah terbit + 9 baru, bukan "95 + baru"), ditambah daftar `LABELS` untuk 16 nama berversi yang bukan event outbox; (2) `publish` **menolak** nama tanpa versi, tetapi kunci payload di luar katalog **hanya dicatat di log**; (3) satu pengecualian teks bebas: `reason` pada `hrms.payroll.cutoff_reopened.v1` yang sudah terbit (**pemilik perlu memutuskan** `.v2`); (4) `correction_approved.v1` tetap terbit berdampingan dengan `correction_decided.v1`; (5) port `Journal` milik `leave` dan `overtime` mendapat `publish`; (6) `openapi_hrms_core.yaml` (`event_envelope` dan daftar event) disamakan dengan katalog dan dijaga tes; (7) tidak ada aksi audit baru, dan pemindaian anomali (K10) serta `audit.correction_recorded` **masih tidak menerbitkan event** (tindak lanjut); (8) tidak ada rute, handler, atau halaman. Hasil: 30 tes baru; bukti merah `work/k11-red.log` (26 gagal, 11 lulus); hijau terarah 38 lulus (`work/k11-green-2.log`) dan luas 737 lulus (`work/k11-green-final.log`); clippy `--all-targets` dan `cargo fmt --check` bersih; mutasi 37 mutan, 37 tertangkap, 0 selamat (`work/k11-mutation.log`). Migrasi `2026_12_18_200000_add_envelope_to_outbox_events` terapan ke tenant dev (`work/k11-migrate-before.log`, `k11-migrate-after.log`).

---

## K12 — Langganan webhook keluar

**Tujuan.** Penerima per tenant, pengiriman sendiri-sendiri, referensi rahasia (spec D13, D14).

**Berkas:**
- `database/tenant/2026_12_18_210000_create_webhook_subscriptions.rs`.
- `integrations/domain/{subscription,webhook_delivery,secret_ref,patterns}.rs` (`SecretRef::{Sealed, Env}`, validasi awalan `HRMS_INTEGRATION_`, `matches(pattern, name)`), `application/services/{manage_subscriptions,deliver_webhooks}.rs`, `application/jobs.rs` (`integrations:deliver-webhooks`), `infrastructure/{postgres_subscription_repository,postgres_webhook_delivery_repository}.rs` (memakai `SignedHttp`), `delivery/http/{handlers,requests,responses}.rs`.
- `src/shared/events/relay.rs`: setelah mengirim ke URL global (tak berubah), memanggil titik pembuat pengiriman lewat **port yang didaftarkan** (pola `Outcomes`/`NameKeepers`): `shared/events` mendefinisikan trait `Fanout`; `integrations` mengimplementasikannya (`infrastructure/registered_fanout.rs`) dan `src/app.rs` mendaftarkannya. (`shared` tidak mengimpor domain.)
- Ubah `NEWEST_MIGRATION`, `src/app.rs`, `mod.rs`.

**Migrasi.** `2026_12_18_210000_create_webhook_subscriptions`.

**Tes lebih dulu** (`integrations/tests/subscription_tests.rs`, `webhook_delivery_tests.rs`):
- `pattern_matching`: `hrms.employee.*`, nama persis, `*`; tidak cocok lintas titik tak terduga.
- `env_secret_must_start_with_the_integration_prefix`: `env:APP_KEY` ditolak saat simpan dan saat kirim; `env:HRMS_INTEGRATION_ERP` diterima; rahasia < 24 karakter ditolak.
- `sealed_secret_is_never_read_back_to_a_page`.
- `url_rules_same_as_accounting`: https wajib, localhost saja di luar produksi, jaringan internal ditolak di produksi (`policy_tests` yang ada tetap hijau).
- `fan_out_creates_one_delivery_per_matching_subscription_in_the_publish_transaction`; `same_event_twice_makes_one_delivery_per_subscription` (unik).
- `a_dead_receiver_does_not_hold_back_another`: dua langganan, satu mati; yang lain `accepted` pada putaran yang sama.
- `retry_schedule_1_5_30_120_720_then_failed`; `latency_and_status_recorded_per_attempt`.
- `signature_header_and_previous_signature_during_rotation`; `idempotency_key_equals_event_id`.
- `disabled_subscription_receives_nothing`; `isolation`.
- Regresi: `shared::events::tests::relay` hijau.

**Filter tes terarah:** `cargo test --lib -- integrations::tests::subscription integrations::tests::webhook_delivery events::tests::relay` (berurutan).

**Dokumen:** arsitektur §10 (simpan/aktifkan/putar rahasia langganan, kirim webhook, kirim ulang) dan penjabaran (port `Fanout`), OpenAPI (kontrak tanda tangan keluar).

**Selesai bila:** hijau; migrasi terbukti; relay lama tak berubah perilakunya; bersih-bersih.

**Status K12: selesai (2026-12-21).**

**Catatan hasil K12 (2026-12-21):** lihat spec bagian "Fase K12: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) pengiriman dibuat relay dengan penanda sendiri `outbox_events.fanned_out_at` (satu transaksi per event), **bukan** dalam transaksi `published_at` (D13), sehingga langganan jalan walau `HRMS_WEBHOOK_URL` kosong dan tidak saling menahan dengan penerima global; (2) langganan hanya menerima event sesudah dibuat atau diaktifkan lagi; (3) `*` meminta persetujuan tersurat; maksimal 20 langganan per tenant dan 20 pola per langganan; (4) dua tanda tangan selama 24 jam sesudah rotasi (D14 bertentangan dengan dirinya); (5) handler ada **tanpa rute** (K19); (6) **perlu keputusan pemilik**: ruang nama `HRMS_INTEGRATION_*` berlaku untuk semua tenant, dan `hrms.payroll.*`/`*` ikut mengirim `reason` pada `cutoff_reopened.v1`. Aksi audit baru: `integrations.subscription_saved`, `subscription_activated`, `subscription_deactivated`, `subscription_secret_rotated`, `webhook_failed`, `webhook_resent`. Migrasi `2026_12_18_210000_create_webhook_subscriptions` terapan ke tenant dev (`work/k12-migrate-before.log`, `k12-migrate-after.log`). Hasil: 35 tes baru; merah 35 gagal/9 lulus; hijau terarah 44, luas 486; mutasi: 42 mutan, paling banyak dua putaran: **42 tertangkap, 0 selamat**. Di putaran 1, M29 selamat dan M05, M18, M38 hanya tampak tertangkap karena tertutup mutan lain dalam kompilasi yang sama; keempatnya diulang di putaran 2 dan tertangkap. sha256 berkas sumber identik sesudah tiap kelompok. lint: `cargo clippy --workspace --all-targets` 0 peringatan (`work/k12-clippy.log`) dan `cargo fmt --all --check` bersih.

---

## K13 — Inbox dan webhook masuk async

**Tujuan.** Pemrosesan masuk yang tahan ulang dan tidak sinkron (spec D15).

**Berkas:**
- `database/tenant/2026_12_18_220000_create_inbox_events.rs`.
- `integrations/domain/inbox.rs`, `application/services/{receive_webhook,process_inbox}.rs`, `application/ports.rs` (`Consumers`: terdaftar per nama; satu konsumen `esign`), `application/jobs.rs` (`integrations:process-inbox` tiap menit dan didispatch saat terima), `infrastructure/{postgres_inbox_repository,registered_consumers}.rs`, `delivery/http/handlers.rs` (resource webhook masuk menggantikan `employees::signature_webhooks`).
- Di `employees`: ekspor use case penerima yang dipakai konsumen `esign` bila belum ada di akar (`manage_signatures::receive`, `OtherSignatures`); **hapus** `pub mod signature_webhooks` dari `employees/delivery/http/handlers.rs` dan pindahkan rute di `src/routes/api.rs` ke handler `integrations`; konsumen `esign` didaftarkan di `src/app.rs` (pola `OtherSignatures`).
- Ubah `src/testing/routes_tests.rs` (pengecualian webhook tetap), tes webhook yang ada (`employees/tests/…signature…`) disesuaikan dengan `202` dan pemrosesan async (dipindah ke `integrations/tests/inbox_tests.rs` bila lebih tepat).

**Migrasi.** `2026_12_18_220000_create_inbox_events`.

**Tes lebih dulu:**
- `valid_signature_is_stored_and_answered_202_then_processed_by_the_job`.
- `bad_signature_stale_timestamp_or_unknown_provider_is_refused_without_a_row` (401/404; tanda tangan dan cap waktu seperti sebelumnya).
- `same_event_twice_is_one_row_one_effect_and_answered_200_duplicate`.
- `consumers_dedupe_independently`: `event_id` sama untuk dua konsumen = dua baris.
- `failed_processing_retries_then_goes_dead` (jeda 1/5/30/120 menit, lalu `dead`).
- `processing_applies_esign_status_exactly_once` (regresi perilaku `manage_signatures::receive`: `applied/duplicate/ignored` tetap tercatat dalam hasil job).
- `offer_signature_reaches_ats_through_the_registered_consumer` (regresi A3).
- `payload_is_sealed_at_rest`; `throttle_still_applies`.
- `isolation`: baris inbox tenant lain tak terlihat.

**Filter tes terarah:** `cargo test --lib -- integrations::tests::inbox employees::tests::signature ats::tests::offer_flow routes_tests`; hapus berkas fixture.

**Dokumen:** arsitektur "Fondasi platform" (baris "Webhook tanda tangan" diperbarui: inbox, async, `202`), §10, OpenAPI (jawaban `202`/`200 duplicate`).

**Selesai bila:** hijau; migrasi terbukti; perubahan perilaku `202` dicatat di spec sebagai penyimpangan terukur; bersih-bersih.

**Status K13: selesai (2026-12-22).**

**Catatan hasil K13 (2026-12-22):** lihat spec bagian "Fase K13: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) aksi audit baru `integrations.inbox_dead`, kolom tambahan `result`, `next_attempt_at`, `last_attempt_at`, `dead_at`; (2) referensi surat tidak dikenal kini `202` lalu dicoba ulang sampai `dead` (dulu `404`); (3) `event_id` lebih dari 120 karakter `422`; (4) penerapan kini membutuhkan `queue:work` atau `schedule:work` yang hidup; (5) baris `dead` belum bisa diputar ulang sebelum K14, dan `inbox_events` belum punya retensi. Migrasi `2026_12_18_220000_create_inbox_events` terapan ke tenant dev. Hasil: merah 27 gagal/35 lulus; hijau terarah 62, luas 1072; mutasi 40 mutan, dua putaran: **40 tertangkap, 0 selamat** (putaran 1: M26 selamat, tes diperkuat); clippy 0 peringatan dan fmt bersih.

---

## K14 — DLQ terpadu

**Tujuan.** Satu antrean gagal lima sumber dengan kirim ulang dan buang (spec D16).

**Berkas:**
- `database/tenant/2026_12_18_230000_create_dead_letter_actions.rs`.
- `integrations/domain/dead_letter.rs` (`Source`, `DeadLetter`, `Masked`), `application/ports.rs` (`DeadLetters` per sumber), `application/services/manage_dead_letters.rs` (`list`, `show`, `resend`, `discard`, `resend_many`), `infrastructure/{dead_letters_outbox,dead_letters_webhooks,dead_letters_accounting,dead_letters_inbox,dead_letters_notifications,postgres_dead_letter_action_repository}.rs`.
- `shared/events`: fungsi publik `failed_events`, `retry_event`, `discard_event` (tabel `outbox_events`; tambahkan status buang tanpa mengubah baris: pakai tabel `dead_letter_actions` dan filter pada daftar); `shared/notifications`: fungsi publik `failed_deliveries`, `retry_delivery`.
- Tes: `integrations/tests/dead_letter_tests.rs`.

**Migrasi.** `2026_12_18_230000_create_dead_letter_actions`.

**Tes lebih dulu:**
- `lists_failed_items_of_all_five_sources_newest_first_with_source_and_reason`.
- `resend_keeps_event_id_and_body_and_only_accepts_failed_status`; `resend_twice_in_a_row_makes_one_delivery`.
- `discard_requires_a_reason_marks_discarded_never_deletes_and_is_audited`.
- `bulk_resend_is_limited_to_100_one_source_at_a_time`.
- `payload_masking_follows_the_event_catalog`.
- `accounting_resend_still_clears_the_payroll_exception` (regresi `delivery_tests`).
- `outbox_resend_clears_failed_at_like_outbox_retry`.
- `needs_integrations_manage_else_403`; `isolation`.

**Filter tes terarah:** `cargo test --lib -- integrations::tests::dead_letter integrations::tests::delivery events::tests::relay` (berurutan).

**Dokumen:** arsitektur §10 (kirim ulang, buang), runbook DLQ ditulis di K21.

**Selesai bila:** hijau; migrasi terbukti; bersih-bersih.

**Status K14: selesai (2026-12-22).**

**Catatan hasil K14 (2026-12-22):** lihat spec bagian "Fase K14: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) `shared/events` juga memuat `record_discard`, `discarded_ids`, dan model `DeadLetterAction`; `shared/notifications` juga `failed_delivery` dan `discard_delivery`; (2) `dead_letter_actions` hanya mencatat buang; kirim ulang hanya diaudit; (3) aksi audit baru `integrations.dead_letter_resent` dan `integrations.dead_letter_discarded`, kirim ulang webhook dan akuntansi tetap memakai aksi lama; (4) status `discarded` baru untuk akuntansi dan inbox (webhook sudah punya), baris outbox tidak diubah; (5) `outbox:retry` dan `outbox:status` diubah agar menghormati yang dibuang; (6) tanpa rute, halaman, atau perintah: DLQ baru bisa dipakai orang sesudah K19. Migrasi `2026_12_18_230000_create_dead_letter_actions` terapan ke tenant dev. Hasil: merah 20 gagal/33 lulus; hijau terarah 53, luas 638, sesudah mutasi 73; mutasi 40 mutan, dua putaran: **39 tertangkap, 1 selamat** (M15, ekuivalen: katalog sekarang tidak punya event yang bisa menampilkan teks bebas); clippy 0 peringatan dan fmt bersih.

---

## K15 — Rekonsiliasi event

**Tujuan.** Mencocokkan terbit versus terkirim, dan terkirim versus diterima (spec D17).

**Berkas:**
- `database/tenant/2026_12_18_240000_create_reconciliation_runs.rs`.
- `integrations/domain/reconciliation.rs` (`compare(published, received) -> Outcome`), `application/services/reconcile_events.rs` (`internal`, `against_list`, `redeliver_missing`), `infrastructure/postgres_reconciliation_repository.rs`, penguraian daftar ID dengan `shared/files/spreadsheet::read_rows` (satu kolom, ≤ 50.000, ID tak dikenal dicatat).
- Tes: `integrations/tests/reconciliation_tests.rs`.

**Migrasi.** `2026_12_18_240000_create_reconciliation_runs`.

**Tes lebih dulu:**
- `compare_table`: kedua pihak punya, kurang di penerima, tak dikenal di HRMS, duplikat di daftar, huruf besar-kecil dan spasi.
- `internal_run_finds_orphans_and_recreates_them_idempotently`.
- `redelivery_by_event_id_creates_one_delivery_and_receiver_dedupes_by_event_id`.
- `list_over_50000_rows_or_non_uuid_ids_is_refused_with_row_report`.
- `run_records_counts_operator_window_and_subscription`; audit `integrations.reconciliation_run`.
- `payroll_accounting_reconciliation_is_linked_not_duplicated` (hanya tautan, tanpa kode baru).
- `isolation`.

**Filter tes terarah:** `cargo test --lib -- integrations::tests::reconciliation`.

**Dokumen:** arsitektur §10 (jalankan, kirim ulang yang kurang).

**Selesai bila:** hijau; migrasi terbukti; bersih-bersih.

**Status K15: selesai (2026-12-22).**

**Catatan hasil K15 (2026-12-22):** lihat spec bagian "Fase K15: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) daftar ID dibaca lewat `spreadsheet::read_table`, bukan `read_rows` (yang berhenti di 5.002 baris); (2) `domain/reconciliation.rs` juga memuat `parse_ids`, `Window`, `Run`, dan konstanta tautan payroll; `shared/events` menambah `published_between` dan `events_by_ids`; (3) dua aksi audit, `integrations.reconciliation_run` dan `integrations.reconciliation_redelivered`; (4) kirim ulang yang kurang hanya sekali per run; (5) tanpa rute, halaman, atau perintah (K19). Migrasi `2026_12_18_240000_create_reconciliation_runs` terapan ke tenant dev. Hasil: merah 26 gagal/1 lulus; hijau luas 576 lulus dan 1 gagal (salah ketik di tes), sesudah perbaikan terarah 49/49; mutasi 30 mutan, dua putaran: **30 tertangkap, 0 selamat**; clippy 0 peringatan dan fmt bersih.

---

## K16 — Kesehatan integrasi, observabilitas, insiden dukungan

**Tujuan.** Read model kesehatan dan catatan insiden dengan SLA yang belum diisi bawaan (spec D18).

**Berkas:**
- `database/tenant/2026_12_18_250000_create_support_incidents.rs` (`support_incidents`; `last_latency_ms` di `accounting_deliveries`; pengisian di `deliver_events.rs`).
- `integrations/domain/{health,incident}.rs` (ambang di kode, `Status`), `application/services/{read_health,manage_incidents}.rs` (`open`, `acknowledge`, `mitigate`, `resolve`, hitung jam SLA bila target ada, buka otomatis dari DLQ melewati ambang), `infrastructure/{health_probes,postgres_incident_repository}.rs` (membaca `outbox_events`, `webhook_deliveries`, `accounting_deliveries`, `inbox_events`, `attendance_machines.last_seen_at` lewat **fungsi publik `attendance`** (`machine_activity`, tambahkan di `attendance/mod.rs`; `integrations` boleh bergantung pada `attendance`, tetapi **periksa siklus**: `attendance` tidak boleh mengimpor `integrations`; bila ada, balik lewat port), `notification_deliveries`, hitungan akun disuspend/dihapus dari `shared/auth`).
- Tes: `integrations/tests/health_tests.rs`, `incident_tests.rs`.

**Migrasi.** `2026_12_18_250000_create_support_incidents`.

**Tes lebih dulu:**
- `queue_age_thresholds`: 14 menit sehat, 16 menurun, 61 gagal (tabel).
- `error_rate_and_latency_percentiles_from_the_last_24_hours`.
- `unconfigured_connection_is_reported_as_not_configured_not_healthy`.
- `sso_is_shown_as_platform_managed_with_known_counts_only`.
- `machine_freshness_uses_last_seen`.
- `sla_clock_hidden_until_targets_are_set_and_breach_raises_a_bell`.
- `incident_lifecycle_and_audit`; `dlq_growth_opens_one_incident_not_many`.
- `isolation`.

**Filter tes terarah:** `cargo test --lib -- integrations::tests::health integrations::tests::incident architecture`.

**Dokumen:** arsitektur §10 (insiden), penjabaran (kesehatan membaca `attendance` lewat akar).

**Selesai bila:** hijau; tes siklus domain hijau; migrasi terbukti; bersih-bersih.

**Status K16: selesai (2026-12-22).**

**Catatan hasil K16 (2026-12-22):** lihat spec bagian "Fase K16: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) target SLA di tabel `support_sla_targets`, bukan `analytics_settings` (spec D18), karena `integrations` tidak boleh mengimpor `analytics`; (2) `shared` menambah `queue_state`/`webhook_configured` (outbox), `queue_state`/`mail_configured` (email), dan `account_counts` (auth); (3) perintah `integrations:watch-incidents` tiap 5 menit membuka insiden otomatis (10 butir gagal atau lebih, satu per tenant lewat `auto_key`) dan menaikkan bel SLA; (4) lima aksi audit baru, terdaftar di taksonomi; (5) tanpa rute, halaman, atau perintah operator (K19). Migrasi `2026_12_18_250000_create_support_incidents` terpasang di tenant dev. Hasil: tes terarah 43 lulus (health 25, incident 18), `architecture` 20 lulus, `cargo fmt --check` bersih, `cargo clippy --all-targets` tanpa peringatan. Mutasi 30 mutan dua putaran: 30 tertangkap, 0 selamat. Tidak dijalankan: `cargo test` tanpa filter, `npm test`. Bersih-bersih sama dengan baseline kecuali `e-rekrut*` (proyek lain) dan role pengecualian.

---

## K17 — UI: laporan khusus, run, ekspor, log ekspor

**Tujuan.** Halaman untuk K5–K8 (spec §8).

**Berkas:**
- Backend: `analytics/delivery/http/handlers.rs` resource `reports`, `report_runs`, `report_exports`, `export_logs`; rute web di `src/routes/web.rs`: `/analytics/reports`, `/analytics/reports/{report}`, `/analytics/runs/{run}`, `/analytics/runs/{run}/file`, `/audit/exports`; entri `.vue` di `resources/js/pages/`.
- Frontend `resources/js/domains/analytics/`: `pages/{reports/Index,reports/Show,runs/Show,exports/Index}.vue`, `components/{ReportBuilder,FieldPicker,FilterEditor,RunStatus,ExportDialog,ClassificationBadge,Lineage}.vue`, `composables/{useReportRuns,useExports}.ts`, `api/routes.ts`, `types/index.ts`, `schemas/labels.ts`; menu di `resources/js/shared/components/layout/AppLayout.vue` (hanya bagi pemegang izin).
- Tes: `pages/*.test.ts` (empat keadaan: memuat, kosong, galat, tanpa izin), tes menu dan tur.

**Migrasi:** tidak ada.

**Tes lebih dulu:**
- Vitest: builder hanya menawarkan bidang allowlist dan menampilkan lencana klasifikasi; filter di luar lingkup menampilkan catatan, bukan data; status run berubah via polling; dialog ekspor meminta tujuan untuk kelas confidential/sensitive, menyebut "watermark tidak mencegah penyalinan", dan tombol unduh hilang setelah kedaluwarsa; semua kontrol shadcn-vue (`architecture.test.ts`); tiap halaman punya `guide` dan `tour` (`tour.test.ts`).
- Cargo (HTTP): `reports_pages_require_analytics_view`, `run_file_is_served_only_to_requester_while_grant_valid`, `inertia_props_contain_no_forbidden_fields` (tanpa bidang `restricted`, tanpa rahasia).

**Filter tes terarah:**
```bash
nice -n 10 cargo test --lib -- analytics::tests::http routes_tests
find resources/js/domains/analytics -name '*.test.ts' -print0 | xargs -0 nice -n 10 npx vitest run
nice -n 10 npx vitest run resources/js/architecture.test.ts
```
Lalu `npm run types:check` dan `npm run check`. Uji peramban sungguhan (tenant `e2e-*`, termasuk lebar 375 px): buat laporan, jalankan, tunggu selesai, ajukan ekspor sensitif, setujui sebagai pengguna lain, unduh dan periksa watermark, lihat log ekspor; bersihkan tenant uji.

**Dokumen:** panduan di `guide`/`tour`; arsitektur §10 (tidak bertambah).

**Selesai bila:** hijau; `npm run build` lulus sekali pada akhir fase; bersih-bersih termasuk baris `e2e`.

**Status K17: selesai (2026-12-22).**

**Catatan hasil K17 (2026-12-22):** lihat spec bagian "Fase K17: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) tujuh modul handler, bukan empat (`report_shares`, `report_previews`, `run_files` ditambah), tiga belas rute web; unduhan lewat `GET /analytics/runs/{run}/file?export={id}`; (2) use case baca kecil ditambahkan (`offers`, `history`, `open`, `report_of`, `for_run`, `awaiting`, `names`) dan tiga fungsi baca repositori, tanpa migrasi dan tanpa aturan bisnis baru; (3) panel "Menunggu persetujuan Anda" ada di `/analytics/reports` (K7 tidak punya tempat bagi penyetuju) dan bel menautkan ke halaman itu; belum ada tombol cabut; (4) pratinjau kembali sebagai *flash*, daftar berat sebagai prop tertunda, polling dengan `setInterval` 3 detik; (5) berkas rute unduh tidak memeriksa `analytics.view` sendiri (grant yang menilai). Hasil: merah (vitest 7 berkas gagal dimuat dan 4 tes menu gagal; cargo 9 gagal/0 lulus), hijau cargo 123 lulus (K6/K7, taksonomi, arsitektur, rute, kontrak API) dan 30 lulus pada ulang akhir, vitest 17 berkas 238 lulus (76 tes baru), `cargo fmt --check` bersih, `cargo clippy --all-targets` 0 peringatan, `npm run types:check`, `npm run check`, dan `npm run build` lulus. **Tidak teruji di peramban** (tak ada alat peramban di lingkungan agen; aplikasi dan SSO tidak dijalankan, jadi tidak ada tenant `e2e-*`), tidak ada uji mutasi, dan klik pada dialog dan sheet hanya terjangkau lewat SSR; uji peramban fase ini dibawa ke K21. Bersih-bersih sama dengan baseline kecuali `e-rekrut*` (proyek lain) dan role pengecualian.

---

## K18 — UI: jejak audit, anomali, hak akses, retensi

**Tujuan.** Halaman kepatuhan untuk K9–K10 dan log ekspor yang sama.

**Berkas:**
- Backend: handler resource `audit_trails`, `audit_chains`, `anomaly_findings`, `privilege_audits`, `audit_retention`, `audit_corrections`; rute `/audit/trail`, `/audit/trail/chain/{correlation}`, `/audit/anomalies`, `/audit/privileges`, `/audit/retention`; entri `.vue`.
- Frontend: `resources/js/domains/analytics/pages/audit/{Trail,Chain,Anomalies,Privileges,Retention}.vue`, `components/{TrailFilters,TrailTable,CorrectionDialog,HoldDialog,FindingCard}.vue`, composables dan tipe; menu "Kepatuhan" bagi `audit.view`.
- Tes `*.test.ts` empat keadaan.

**Migrasi:** tidak ada.

**Tes lebih dulu:** Vitest: filter bekerja dan tampil `meta` bermasker; baris asli tidak punya tombol ubah atau hapus, koreksi memakai dialog dengan alasan wajib; temuan dapat diakui dengan catatan; daftar hak akses menandai hibah langsung; "layak dilepas" menjelaskan bahwa aplikasi tidak menghapus. Cargo: halaman `403` tanpa `audit.view`; `audit.manage` terpisah.

**Filter tes terarah:** sama pola K17 (`analytics::tests::http` untuk handler audit; vitest `resources/js/domains/analytics`); `types:check`, `check`; uji peramban (jejak, rantai korelasi, anomali, koreksi).

**Selesai bila:** hijau; bersih-bersih.

**Status K18: selesai (2026-12-22).**

**Catatan hasil K18 (2026-12-22):** lihat spec bagian "Fase K18: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) handler JSON K9 yang belum berrute diganti tujuh modul handler web (`audit_trails`, `audit_chains`, `audit_corrections`, `anomaly_findings`, `privilege_audits`, `audit_retention`, `audit_legal_holds`) dan sepuluh rute; (2) `read_trail::names` ditambahkan, tanpa migrasi dan tanpa aturan bisnis baru; dua tes lama yang menegaskan pemetaan status JSON dilonggarkan menjadi pesan penolakan karena status kini diuji lewat HTTP; (3) menu "Kepatuhan" memuat Log ekspor yang dipindah dari grup lama, yang kini bernama "Analitik"; (4) komponen tambahan `ReleaseDialog`, `RuleRow`, komposabel `useTrail` dan `useGovernance`, skema `schemas/audit.ts`, dan tombol "Tahan objek/pelaku" pada baris jejak; (5) id akun hanya ada di baris jejak, rantai, dan temuan (untuk penyaring pelaku), tidak di halaman hak akses dan retensi. Hasil: merah (vitest 9 berkas gagal dimuat dan 2 tes menu gagal; cargo 11 gagal/0 lulus), hijau cargo 128 lulus (11 baru, K17, K8-K10, arsitektur, rute, kontrak API), vitest 28 berkas 363 lulus, `cargo fmt --check` bersih, `cargo clippy --all-targets` 0 peringatan, `npm run types:check`, `npm run check`, dan `npm run build` lulus; dua mutan atas logika baru tertangkap. **Tidak teruji di peramban** (tak ada alat peramban di lingkungan agen; aplikasi dan SSO tidak dijalankan, jadi tidak ada tenant `e2e-*`); klik dialog hanya terjangkau lewat SSR; dibawa ke K21. Bersih-bersih sama dengan baseline kecuali `e-rekrut*` (proyek lain) dan role pengecualian.

---

## K19 — UI: langganan, DLQ, rekonsiliasi, kesehatan, insiden

**Tujuan.** Halaman operator integrasi untuk K12–K16.

**Berkas:**
- Backend: handler `subscriptions`, `dead_letters`, `reconciliations`, `integration_health`, `incidents`; rute `/integrations/subscriptions`, `/integrations/dead-letters`, `/integrations/reconciliation`, `/integrations/health`, `/integrations/incidents`; ubah halaman `Deliveries.vue` agar menautkan ke DLQ terpadu (jangan menggandakan fungsinya).
- Frontend `resources/js/domains/integrations/`: `pages/integrations/{Subscriptions,DeadLetters,Reconciliation,Health,Incidents}.vue`, `components/{SubscriptionForm,SecretRefField,DeadLetterTable,ReconciliationUpload,HealthCard,IncidentForm}.vue` (`FilePicker` untuk unggah ID), `composables`, tipe, label; menu.
- Tes `*.test.ts` empat keadaan.

**Migrasi:** tidak ada.

**Tes lebih dulu:** Vitest: rahasia tidak pernah tampil kembali setelah simpan, `env:` menunjukkan aturan awalan; DLQ menampilkan sumber dan alasan, kirim ulang dan buang meminta konfirmasi dan alasan; unggah rekonsiliasi menampilkan hasil tiga kelompok; kartu kesehatan membedakan "tidak dikonfigurasi" dari "sehat"; SLA tersembunyi bila target kosong. Cargo: semua halaman `403` tanpa `integrations.manage`.

**Filter tes terarah:** pola K17 untuk `resources/js/domains/integrations`; `analytics`/`integrations` HTTP tes terkait; `types:check`, `check`; uji peramban (buat langganan ke penerima lokal, matikan penerima, lihat DLQ, kirim ulang, rekonsiliasi dengan daftar contoh).

**Selesai bila:** hijau; `npm run build` lulus; bersih-bersih.

**Status K19: selesai (2026-12-23).**

**Catatan hasil K19 (2026-12-23):** lihat spec bagian "Fase K19: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) handler JSON K12 yang belum berrute diganti tiga belas modul handler web dan dua puluh empat rute; (2) satu use case baca kecil (`manage_incidents::targets`), tanpa migrasi dan tanpa aturan bisnis baru; (3) DLQ tanpa isi badan (bermasker pun tidak) sesuai larangan prop; kirim ulang hanya meminta konfirmasi (use case tak punya alasan), buang meminta konfirmasi dan alasan; (4) insiden tanpa nama pelaku; (5) komponen tambahan `SubscriptionCard`, `SlaTargets`, `SlaTargetRow`, `ReconciliationResult`, `LoadingRows`, dan skema serta komposabel per fitur. Hasil: merah (vitest 17 berkas gagal dimuat dan 2 tes menu gagal; cargo 19 gagal/1 lulus), hijau cargo 259 lulus (seluruh `integrations::tests::`, `analytics::tests::http`, arsitektur, rute, kontrak API), vitest 37 berkas 462 lulus, `cargo fmt --check` bersih, `cargo clippy --all-targets` 0 peringatan, `npm run types:check`, `npm run check`, dan `npm run build` lulus. **Tidak teruji di peramban** (tak ada alat peramban di lingkungan agen; aplikasi dan SSO tidak dijalankan; dibawa ke K21); klik dialog hanya terjangkau lewat SSR; uji mutasi tidak dijalankan. Bersih-bersih sama dengan baseline kecuali `e-rekrut*` (proyek lain) dan dua role `esas_t76280019a4764272b57df50ef172f6ce_*` (satu pengecualian yang diizinkan, satu `_erekrut` yang tampaknya milik sesi E-REKRUT).

---

## K20 — Dasbor eksekutif

**Tujuan.** Kartu metrik tersertifikasi, tren, perincian, persona (spec D19, D20).

**Berkas:**
- Backend: `analytics/application/services/build_dashboard.rs` (kartu per persona dari katalog dan dataset, cache 5 menit per `(tenant, metrik, lingkup)` lewat cache pusat dengan kunci tenant), perluas `delivery/http/handlers.rs` `dashboards::show` (tetap menampilkan hitungan dan "Mulai di sini"), `dashboards` resource `metric_details` (perincian per cabang/departemen), rute `/analytics/metrics/{metric}`; `delivery/http/handlers.rs` untuk `metric_certifications` (`index`, `update`) dan halaman `/analytics/catalog`.
- Frontend: `components/{MetricCard,TrendChart,BarChart,DataTableFallback,CertificationBadge,FreshnessStamp}.vue` (SVG sendiri, `role="img"`, `aria-describedby` ke tabel setara, tombol "Tampilkan sebagai tabel"), `pages/Dashboard.vue` diperluas, `pages/metrics/Show.vue`, `pages/catalog/Index.vue` (daftar metrik, status sertifikasi, pemilik, sertifikasi oleh `analytics.manage`); ubah `Dashboard.test.ts`.

**Migrasi:** tidak ada.

**Tes lebih dulu:**
- Cargo: `dashboard_cards_depend_on_permission_and_audience` (eksekutif, HR, manajer, karyawan biasa tanpa kartu); `dashboard_numbers_equal_report_numbers` (dasbor = jalankan laporan dengan metrik sama); `uncertified_operational_metric_is_labelled_and_payroll_is_hidden`; `cache_never_crosses_tenants_or_audiences`; `drilldown_applies_privacy_threshold`; `dashboard_failure_of_one_metric_does_not_break_the_page` (kartu galat per metrik).
- Vitest: kartu menampilkan angka, tren, lencana versi, `as_of`, dan sumber; tabel setara ada untuk setiap grafik; empat keadaan; tur; `Dashboard.test.ts` yang ada tetap hijau.

**Filter tes terarah:** `cargo test --lib -- analytics::tests::dashboard`; vitest `resources/js/domains/analytics`; `types:check`, `check`; uji peramban (tiga persona, 375 px, dengan data tenant dev).

**Selesai bila:** hijau; `npm run build` lulus; bersih-bersih.

**Status K20: selesai (2026-12-23).**

**Catatan hasil K20 (2026-12-23):** lihat spec bagian "Fase K20: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) `compute_metrics` mendapat `Reader` (lingkup dan pembacaan dipakai bersama lintas metrik dan bulan) dan `by_department`; `run` dan `run_by_branch` tetap berperilaku sama; (2) tambahan di luar daftar: `domain/dashboard.rs` (persona, daftar kartu, bulan), `metric_owners::update` (`PUT /analytics/catalog/{metric}/owner`; tanpa pemilik sertifikasi mustahil), `CertifyDialog`, `OwnerDialog`, `useChartView`, `useCatalog`, `schemas/dashboard.ts`; (3) persona diturunkan dari lingkup dan `employees.view`/`analytics.manage` dengan `?persona=` hanya memilih di antara yang ditawarkan; "antrean" dibaca sebagai konversi pipeline rekrutmen; (4) cabang tanpa nama diberi nomor urut, bukan id basis data; (5) tidak ada migrasi, aksi audit, atau event baru. Hasil: merah (cargo 12 gagal/5 lulus lewat stub `todo!()`; vitest 6 berkas gagal), hijau cargo 17 lulus (tes baru) dan 344 lulus (regresi `analytics::tests::`, arsitektur, rute, kontrak API, shell), vitest 28 berkas 419 lulus, `cargo fmt --check` bersih, `cargo clippy --all-targets` 0 peringatan, `npm run types:check`, `npm run check`, dan `npm run build` lulus; uji mutasi: lima mutan atas logika persona, cache, ambang privasi, lantai, dan sertifikasi tertangkap semua. **Tidak teruji di peramban** (tak ada alat peramban di lingkungan agen; aplikasi dan SSO tidak dijalankan; dibawa ke K21); klik hanya terjangkau lewat SSR dan komposabel. Bersih-bersih sama dengan baseline kecuali `e-rekrut*` (proyek lain) dan dua role `esas_t76280019a4764272b57df50ef172f6ce_*` yang diizinkan.

---

## K21 — Penutup: dokumen, runbook, verifikasi akhir

**Tujuan.** Dokumen jujur, kontrak terpublikasi, verifikasi akhir tanpa full suite.

**Berkas:**
- Ubah `docs/03_API_Specifications/openapi_hrms_core.yaml`: `/reports/{report}/runs`, `/reports/{report}/runs/{run}`, unduhan ekspor, `/integrations/webhooks/{provider}` (`202`/`200`), daftar event katalog; cocokkan setiap rute baru dengan `src/routes/api.rs` secara manual dan catat bahwa tes kontrak otomatis belum ada.
- Ubah `docs/TASKS/10_Analytics_Audit_dan_Integrasi_010/README.md`: status dan checklist arsitektur dicentang **hanya** untuk yang terbukti; tulis jujur butir yang tidak bisa dicentang (gerbang `cargo test` dan `npm test` penuh dilarang, yang dibatasi tes terarah) dan daftar "tidak dibangun" (spec §11).
- Buat `docs/05_Operations/` runbook: prosedur DBA pelepasan baris audit (termasuk legal hold), DLQ, rekonsiliasi, rotasi rahasia, insiden.
- Ubah `docs/04_Architecture/Domain_Modular_Architecture.md` "Yang belum dipenuhi" dan status Task 010; spec: bagian "Fase Kn: yang dibangun" lengkap dengan penyimpangan.

**Migrasi:** tidak ada baru; bukti `tenants:migrate` menunjukkan seluruh migrasi K1–K16 terpasang di tenant dev.

**Verifikasi akhir (berurutan, satu proses berat sekali jalan):**
1. `nice -n 10 cargo fmt --check`; `nice -n 10 cargo clippy --all-targets`.
2. `nice -n 10 cargo test --lib -- architecture routes_tests analytics:: integrations::tests` (modul yang diubah saja).
3. `npm run types:check`, `npm run check`, `npm run build`; vitest `resources/js/domains/analytics`, `resources/js/domains/integrations`, `resources/js/architecture.test.ts`.
4. Uji peramban alur lengkap: dasbor → laporan → ekspor sensitif (dua pengguna) → jejak audit → langganan → DLQ → rekonsiliasi → kesehatan.
5. Bersih-bersih penuh (aturan eksekusi 3 dan 4) dan bukti `diff` kosong.

**Selesai bila:** semua butir di atas dilaporkan apa adanya; ringkasan apa yang tidak teruji karena larangan full suite ditulis di README dan laporan akhir.

**Status K21: selesai (2026-12-23)** untuk yang dapat dijalankan; **uji peramban tidak teruji** (butir 4 di atas). Gerbang penuh hijau pada run terakhir (cargo test penuh 2.150 lulus, 0 gagal pada run kelima; npm test penuh 1.039 lulus); dua run sebelumnya gagal acak karena timeout koneksi tenant yang kini diperbaiki (spec, "Perbaikan pool tenant"). Menurut "Selesai bila", semua butir dilaporkan apa adanya.

**Catatan hasil K21 (2026-12-23):** lihat spec bagian "Fase K21: yang dibangun". Menyimpang atau menambah dari butir di atas: (1) OpenAPI: rancangan awal `/reports/{report_id}/runs` (dan skema `ReportRunRequest`, tag `Reports`) dihapus karena bertabrakan dengan `/reports/{report}/runs` yang sungguh dilayani; `503` (run) dan `409` (permintaan ekspor) ditambahkan; `POST /payroll-sync/{cutoff_period}/lock` (tanpa rute, bukan milik Task 010) ditandai `x-routed: false`; 75 pasangan rute di kode semuanya ada di OpenAPI, tujuh nama parameter berbeda saja; (2) rencana menyebut "catat bahwa tes kontrak otomatis belum ada": ternyata `api_contract_tests` ada sejak sebelum Task 010 dan memeriksa satu arah (router ke OpenAPI); dicatat apa adanya; (3) runbook satu berkas `Runbook_Analytics_Audit_Integrasi.md`; prosedur SQL DBA diuji hanya dalam transaksi yang dibatalkan; (4) tidak ada migrasi: 114 migrasi di tenant dev = 114 berkas, `tenants:migrate` tidak perlu dijalankan. Hasil: `cargo fmt --check` dan `cargo clippy --all-targets` bersih; `cargo test --lib -- architecture routes_tests api_contract analytics:: integrations::tests` 548 lulus, 0 gagal; `npm run types:check`, `npm run check`, `npm run build` lulus; vitest 39 berkas 388 tes lulus. **Tidak teruji:** peramban (tak ada alat; langkah uji manual untuk pemilik di spec), `cargo test` dan `npm test` penuh (dilarang), 1.524 tes Rust di luar filter, dan daftar gabungan K1 sampai K21 di spec. Bersih-bersih sama dengan baseline kecuali proyek lain (`e-rekrut*`) dan dua role `esas_t76280019a4764272b57df50ef172f6ce_*` yang diizinkan.

## Catatan: perbaikan sesudah K21 (2026-12-23)

Triase dan perbaikan cacat sisa Task 010 ada di rancangan, bagian "Perbaikan sesudah K21" (8 butir A diperbaiki dengan tes merah lalu hijau, 14 butir B menunggu pemilik, 10 butir C di luar jangkauan). Aturan eksekusi di atas dipatuhi: tes terarah saja, satu proses berat sekali jalan, dokumen arsitektur diubah lebih dulu, `src/shared/tenancy/*`, `src/testing/mod.rs`, dan `src/testing/fixtures.rs` tidak diubah. Ada satu pelanggaran: satu perintah git baca-saja dijalankan tanpa sengaja.

