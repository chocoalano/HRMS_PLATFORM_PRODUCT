# Task 007: reimbursement, kasbon, dan jembatan payroll, rencana

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Langkah memakai kotak centang.

**Goal:** Tiga domain yang utuh: reimbursement, kasbon, dan jembatan payroll (periode berstatus, snapshot, kunci empat-mata, ekspor idempoten, pengakuan, rekonsiliasi, buka kembali).

**Architecture:** Dua domain kosong (`reimbursement`, `cash_advance`) diisi mengikuti pola `overtime` (repository trait, service dengan `Ports`, handler tipis). Persetujuan lewat `approvals` dengan dua `Subject` baru. `payroll` ditambah snapshot berbaris-komponen yang membaca `reimbursement` dan `cash_advance` lewat akarnya.

**Tech Stack:** Laravel for Rust (`laravel::db`, `#[model]`, `Valid<T>`), PostgreSQL per tenant, Inertia + Vue 3 + shadcn-vue.

**Spec:** `docs/superpowers/specs/2026-12-15-task-007-payroll-reimbursement-kasbon-design.md` (kode keputusan R1–R7, K1–K6, P1–P10 dirujuk di bawah).

## Global Constraints

- Tabel tenant baru di `database/tenant/YYYY_MM_DD_HHMMSS_<nama>.rs` (setelah `2026_12_15_980000`), punya `tenant_id`, tanpa foreign key ke tabel pusat; berkas yang sudah dijalankan tidak diubah.
- Handler tanpa query atau transaksi; use case menerima `Ports`; satu `mod.rs` per domain.
- Setiap mutation: audit, transaksi, dan baris di tabel keputusan `Domain_Modular_Architecture.md` §10; peristiwa outbox bila README menyebutnya.
- UI Indonesia; hanya komponen shadcn-vue; tiap halaman punya `guide` dan `tour` (`data-tour`); empat keadaan (pending, kosong, error, tanpa izin).
- Setelah tiap fase: `cargo fmt` (hanya berkas sendiri), `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm test`, `npm run types:check`, `npm run build`; lalu hapus database dan role tes dan buktikan bersih.
- Dua sesi bisa menulis bersamaan dan ini bukan repositori git: cek proses `cargo` dan waktu ubah berkas sebelum menulis; migrasi tenant baru dijalankan ke tenant dev setelah selesai.

## Review Focus

- Klaim jumlah nol, negatif, atau di atas `i64` ditolak, bukan dibulatkan.
- Dua klaim dikirim bersamaan yang bersama-sama melewati plafon: yang kedua ditolak (kunci per karyawan).
- Struk yang sama diunggah ulang setelah klaim pertama ditolak: boleh; setelah disetujui: ditolak.
- Kasbon dengan jumlah pecahan cicilan (mis. 1.000.000 dalam 3 bulan): jumlah cicilan persis sama dengan pokok.
- Periode dikunci lalu gaji baru dicatat atau cuti disetujui: snapshot tidak berubah.
- Dua orang menekan Kunci bersamaan, atau penyusun pratinjau menekan Kunci: hanya satu yang berhasil, penyusun ditolak.
- Ekspor dibuat dua kali, atau pengakuan dikirim dua kali: tidak ada baris ganda.
- Buka kembali lalu kunci lagi: klaim dan cicilan masuk ke versi baru tepat sekali.

---

## Fase 1: Reimbursement

### Task 1: Dasar bersama (izin, subjek persetujuan, tabel)

**Files:**
- Modify: `src/shared/auth/access.rs` (izin `REIMBURSEMENT_MANAGE`, `CASH_ADVANCE_MANAGE`, `PAYROLL_LOCK`, `PAYROLL_REOPEN`; `ALL` menjadi 23; peran bawaan sesuai spec)
- Modify: `src/domains/approvals/domain/request.rs` (`Subject::{Reimbursement, CashAdvance}`, `ALL` 4 isi, `as_str` `reimbursement`/`cash_advance`)
- Modify: `src/domains/approvals/infrastructure/bell_notices.rs`, `delivery/http/handlers.rs`, `delivery/http/responses.rs` (tiap `match Subject` mendapat dua cabang: izin kelola dan alamat `/reimbursements/request-decisions/{id}`, `/cash-advances/request-decisions/{id}`; tidak ada lampiran)
- Create: `database/tenant/2026_12_15_990100_create_reimbursement_tables.rs` (`reimbursement_categories`, `reimbursement_claims`), `2026_12_15_990200_grant_task_007_permissions.rs` (memberi izin ke peran bawaan tenant yang ada; ikuti `2026_12_14_280000_grant_new_permissions_to_default_roles.rs`)
- Modify: `src/testing/architecture_tests.rs` hanya bila graf dependensi menolak `payroll -> reimbursement`/`cash_advance`; ubah `Domain_Modular_Architecture.md` dahulu.

**Interfaces:**
- Produces: `permission::{REIMBURSEMENT_MANAGE, CASH_ADVANCE_MANAGE, PAYROLL_LOCK, PAYROLL_REOPEN}`; `Subject::{Reimbursement, CashAdvance}`.

- [ ] Tes: `Subject::parse("reimbursement") == Some(Subject::Reimbursement)`; `Subject::ALL.len() == 4`; peran `hr_officer` memegang `reimbursement.manage`, `hr_manager` memegang `cash_advance.manage`, tidak ada peran bawaan memegang `payroll.lock`.
- [ ] Jalankan: `cargo test approvals` dan `cargo test access`; harus gagal dahulu, lalu lulus setelah implementasi.
- [ ] Tabel `reimbursement_categories`: `name`(80) unik per tenant, `per_claim`/`per_month`/`per_year` bigint nullable, `needs_receipt` bool, `taxable` bool, `min_service_months` int, `archived_at` nullable. Tabel `reimbursement_claims`: `employee_id`, `category_id`, `amount` bigint, `expense_date`, `description`(500), `receipt_path`/`receipt_name`/`receipt_sha256` nullable, `status`(10), `requested_by_sub`, `cutoff_id` bigint nullable, `paid_at`, `paid_ref`, `paid_by_sub` nullable; indeks `(tenant_id, status)`, `(tenant_id, employee_id, expense_date)`, `(tenant_id, receipt_sha256)`.

### Task 2: Aturan murni reimbursement

**Files:**
- Create: `src/domains/reimbursement/domain/{category.rs,claim.rs}`; isi `policies.rs`, `errors.rs`, `events.rs` (baru, ikuti `overtime`)

**Interfaces:**
- Produces: `ClaimStatus {Pending, Approved, Rejected, Cancelled, Paid}`; `Category`; `Claim`; `ReimbursementRefusal` (`UnknownCategory, Archived, NotEligible, BadAmount, FutureDate, TooOld, NeedsReceipt, BadReceipt, OverClaimLimit, OverMonthLimit, OverYearLimit, DuplicateReceipt, DuplicateClaim, UnknownClaim, NotPending, NotTheirs, NotApproved, NoRecord`); `fn check_limits(category: &Category, amount: i64, held_month: i64, held_year: i64) -> Result<(), ReimbursementRefusal>`; `fn eligible(months_served: i64, category: &Category) -> bool`; `const MAX_AGE_DAYS: i64 = 60`; `const MAX_RECEIPT_BYTES: usize = 5 * 1024 * 1024`.

- [ ] Tes `policies`: batas per klaim 500.000 menolak 500.001 (`OverClaimLimit`); per bulan 1.000.000 dengan terpakai 900.000 menolak 100.001 dan menerima 100.000; `amount <= 0` menolak `BadAmount`; kategori tanpa batas menerima `i64::MAX / 2`.
- [ ] Implementasi fungsi di atas tanpa I/O.

### Task 3: Repository, use case, dan tes

**Files:**
- Create: `infrastructure/{records.rs,mappers.rs,postgres_reimbursement_repository.rs,tenant_journal.rs,attendance_adapter?}` (tanpa adapter bila tak perlu); `application/{commands.rs,ports.rs,services/request_reimbursement.rs,services/report_reimbursement.rs}`; wiring di `mod.rs` seperti `overtime/mod.rs`
- Test: `src/domains/reimbursement/tests/{repository_tests.rs,service_tests.rs,flow_tests.rs}`

**Interfaces:**
- Produces (dari akar `reimbursement`): `request_reimbursement::{save_category, archive_category, request, decide, cancel, mark_paid, categories, claims_of, claims_between}`; untuk payroll: `payable(ports, scope, through: Date) -> Vec<Claim>` (disetujui, `cutoff_id` kosong, `expense_date <= through`), `attach_to_cutoff(ports, scope, ids: &[u64], cutoff_id: u64)`, `detach_from_cutoff(ports, scope, cutoff_id)`, `settle_cutoff(ports, scope, cutoff_id, reference: &str)` (menjadi `Paid`).
- Consumes: `run_approvals::{submit, decide, cancel, of, lapsed, lapse, close, voided, answers}` seperti `request_overtime`.

- [ ] Tes `service_tests`: ajukan di dalam plafon memberi klaim `Pending` dan satu permintaan persetujuan; klaim kedua yang melewati plafon bulan ditolak; struk sama (sidik) dengan klaim aktif ditolak `DuplicateReceipt`, setelah ditolak diterima; keterangan, kategori, tanggal, jumlah sama ditolak `DuplicateClaim`; karyawan di bawah masa kerja minimal ditolak `NotEligible`; penyetuju menyetujui lalu status `Approved`; pengaju tidak bisa memutuskan klaimnya sendiri; `mark_paid` hanya dari `Approved`; `cancel` hanya oleh pemilik saat `Pending`.
- [ ] Tes `repository_tests`: jumlah terpakai per bulan dan tahun mengabaikan `Rejected` dan `Cancelled`; `payable` mengabaikan yang sudah punya `cutoff_id`.
- [ ] Implementasi: kunci transaksi per karyawan seperti `lock` di lembur; berkas struk lewat `shared/files/vault.rs` (ikuti lampiran cuti); audit `reimbursement.{category_saved,category_archived,requested,approved,rejected,cancelled,paid}`; peristiwa outbox `hrms.reimbursement.paid.v1`.
- [ ] Jalankan: `cargo test reimbursement`; hasil lulus.

### Task 4: HTTP, halaman, dan dokumen fase 1

**Files:**
- Create: `delivery/http/{handlers.rs,requests.rs,responses.rs}` (resource: `reimbursements` index/store/destroy, `reimbursement_decisions` update, `reimbursement_receipts` show, `reimbursement_categories` store/update/destroy, `reimbursement_payments` store); `resources/js/domains/reimbursement/{pages/reimbursement/Index.vue,components,composables,schemas,types,api/routes.ts,index.ts}`; entri `resources/js/pages/reimbursement/Index.vue`
- Modify: `src/routes/web.rs`, `resources/js/shared/components/layout/AppLayout.vue` (menu), `resources/js/shared/lib/labels.ts`, `docs/04_Architecture/Domain_Modular_Architecture.md` (§10: baris mutation reimbursement, domain berisi kode, dependensi), `docs/TASKS/07_.../README.md`

- [ ] Tes alur HTTP (`flow_tests`): karyawan mengajukan dengan struk lewat `app.post`, HR menyetujui lewat `app.put`, HR menandai dibayar; tanpa izin `reimbursement.manage` kategori ditolak 403; struk hanya bisa diunduh pemilik atau pemegang izin, dan unduhan tercatat audit.
- [ ] Tes halaman `pages.test.ts`: keadaan kosong, error, tanpa izin, pending; tur menunjuk elemen yang ada.
- [ ] Jalankan seluruh gerbang fase (Global Constraints).

---

## Fase 2: Kasbon

### Task 5: Tabel, aturan murni, dan jadwal cicilan

**Files:**
- Create: `database/tenant/2026_12_15_990300_create_cash_advance_tables.rs` (`cash_advance_policies` satu baris per tenant; `cash_advances`: `employee_id, principal, tenor, reason, status(12), requested_by_sub, disbursed_on, disbursed_ref, disbursed_by_sub, settled_on`; `cash_advance_installments`: `advance_id, number, period` `YYYY-MM`, `amount`, `status(10)`, `cutoff_id`, `note`; `reconciliation_exceptions` milik payroll dibuat di Task 8); `domain/{policy.rs,advance.rs,schedule.rs}`

**Interfaces:**
- Produces: `AdvanceStatus {Pending, Approved, Rejected, Cancelled, Active, Settled}`; `InstallmentStatus {Scheduled, Deducted, Failed, Waived, Settled}`; `fn schedule(principal: i64, tenor: u32, first_period: &str) -> Vec<(u32, String, i64)>` (jumlah semua cicilan == pokok; sisa di cicilan terakhir); `fn ceiling(policy: &Policy, monthly_wage: i64) -> i64`; `fn deduction_cap(period_pay: i64, percent: u8) -> i64`; `CashAdvanceRefusal` (`NoSalary, OverCeiling, BadTenor, TooManyOpen, NotEligible, BadAmount, UnknownAdvance, NotPending, NotApproved, NotActive, NotTheirs, NoRecord`).

- [ ] Tes: `schedule(1_000_000, 3, "2026-02")` memberi `[333_333, 333_333, 333_334]` pada `2026-02`, `2026-03`, `2026-04`; melewati akhir tahun (`2026-12` + 2 → `2027-01`); `ceiling` 3× gaji 5.000.000 = 15.000.000; `deduction_cap(4_000_000, 50) == 2_000_000`.
- [ ] Implementasi fungsi murni.

### Task 6: Repository, use case, HTTP, halaman

**Files:** seperti Task 3 dan 4 untuk `cash_advance` (`request_cash_advance`: `save_policy, request, decide, cancel, disburse, settle_early, advances_of, outstanding`; halaman `/cash-advances`; rute `cash_advances`, `cash_advance_decisions`, `cash_advance_disbursements`, `cash_advance_settlements`, `cash_advance_policy`).

**Interfaces:**
- Produces untuk payroll: `due(ports, scope, period: &str) -> Vec<Installment>` (status `Scheduled`, `period <= period`, tanpa `cutoff_id`); `attach_to_cutoff(ports, scope, ids: &[u64], cutoff_id: u64)`; `detach_from_cutoff(ports, scope, cutoff_id)`; `settle_cutoff(ports, scope, cutoff_id, failed: &[u64])` (yang dipotong menjadi `Deducted`, yang gagal menjadi `Failed`; kasbon yang semua cicilannya selesai menjadi `Settled`); `postpone(ports, tenant, actor, installment_id)` (cicilan gagal digeser: baris baru di akhir jadwal, yang lama `Waived` dengan catatan); `waive(ports, tenant, actor, installment_id, reason)`; `outstanding(ports, scope) -> i64`.
- Consumes: `Subject::CashAdvance`, `payroll::salary_on` hanya lewat port gaji yang diserahkan `payroll`? Tidak: `cash_advance` tidak boleh bergantung pada `payroll`; gaji bulanan diterima sebagai port `Wages` (`fn monthly_wage(scope, employee_id) -> Option<i64>`) yang diikat di `src/app.rs` seperti `PayCalendar`.

- [ ] Tes layanan: pengajuan di atas kelipatan batas ditolak `OverCeiling`; tenor di atas batas ditolak; karyawan dengan kasbon terbuka ditolak `TooManyOpen`; pencairan membuat jadwal sama dengan `schedule`; pelunasan dipercepat menutup cicilan tersisa (`Settled`) dan kasbon `Settled`; pelunasan dua kali ditolak `NotActive`.
- [ ] Tes alur HTTP dan halaman seperti Task 4; dokumen §10 dan README.
- [ ] Gerbang fase.

---

## Fase 3: Jembatan payroll

### Task 7: Tabel dan aturan murni periode

**Files:**
- Create: `database/tenant/2026_12_15_990400_create_payroll_cutoff_tables.rs` (`payroll_cutoffs`: `period`(7), `version`, `state`(12), `from_date`, `to_date`, `prepared_by_sub`, `prepared_at`, `locked_by_sub`, `locked_at`, `reopen_reason`, unik `(tenant_id, period)`; `payroll_snapshots`: `cutoff_id`, `version`, `state` (`draft`,`final`,`superseded`), `rule_version` string, `total` bigint; `payroll_snapshot_lines`: `snapshot_id`, `employee_id`, `component`(24), `amount` bigint (bertanda), `source_type`(24), `source_id` bigint nullable, `taxable` bool, `detail`(200); `payroll_exports`: `cutoff_id`, `version`, `idempotency_key` unik, `contract`, `checksum`, `payload` json, `acknowledged_ref`, `acknowledged_total`, `acknowledged_by_sub`, `acknowledged_at`; `payroll_exceptions`: `cutoff_id`, `kind`(24), `subject_id`, `amount`, `status`(10), `note`, `resolved_by_sub`, `resolved_at`; `payroll_slip_views`: `snapshot_id`, `employee_id`, `viewed_at`); `domain/{cutoff.rs,snapshot.rs}`; `domain/policies.rs` ditambah

**Interfaces:**
- Produces: `CutoffState {Preview, Locked, Exported, Acknowledged}`; `fn next_allowed(from: CutoffState) -> &[CutoffState]`; `Component {BasePay, UnpaidLeave, Overtime, Reimbursement, CashAdvance}` dengan `as_str`; `fn may_lock(prepared_by: &str, locker: &str, blockers: usize) -> Result<(), PayrollRefusal>` (`SamePerson`, `Blocked`); `PayrollRefusal` ditambah `NotPreview, NotLocked, NotExported, AlreadyFinal, SamePerson, Blocked, PriorOpen, NeedsReason, UnknownCutoff, TotalMismatch, DuplicateAck`; `fn idempotency_key(tenant: &str, period: &str, version: u32) -> String` (`<tenant>:<period>:v<versi>`).

- [ ] Tes: `may_lock("a","a",0) == Err(SamePerson)`; `may_lock("a","b",2) == Err(Blocked)`; `may_lock("a","b",0) == Ok`; tidak ada jalan dari `Acknowledged` ke `Preview` kecuali lewat buka kembali; kunci idempoten sesuai contoh `t1:2026-12:v2`.
- [ ] Implementasi.

### Task 8: Pratinjau, kunci, ekspor, pengakuan, rekonsiliasi, buka kembali

**Files:**
- Create: `application/services/run_cutoff.rs` (pratinjau dan snapshot, kunci), `application/services/bridge_export.rs` (ekspor, pengakuan, pengecualian, buka kembali); `infrastructure/postgres_cutoff_repository.rs`; port baru di `application/ports.rs` (`Claims`, `Advances`: diikat ke akar `reimbursement` dan `cash_advance`; `Outbox`)
- Modify: `domain/repositories.rs` (`CutoffRepository`), `mod.rs`
- Test: `src/domains/payroll/tests/{cutoff_tests.rs,bridge_tests.rs}`

**Interfaces:**
- Produces: `run_cutoff::{prepare(ports, tenant, actor, period) -> Done<Cutoff>, readiness(ports, scope, period) -> Readiness {blockers: Vec<String>, warnings: Vec<String>}, lock(ports, tenant, actor, period) -> Done<Cutoff>}`; `bridge_export::{export(ports, tenant, actor, period) -> Done<Export>, acknowledge(ports, tenant, actor, period, reference: &str, received_total: i64) -> Done<Cutoff>, resolve_exception(ports, tenant, actor, id, decision: Resolution, note) -> Done<()>, reopen(ports, tenant, actor, period, reason: &str) -> Done<Cutoff>}`.
- Consumes: `simulate` yang ada (P2 memakai `compute`); `reimbursement::payable`, `cash_advance::due`, `attach_to_cutoff`, `detach_from_cutoff`, `settle_cutoff`.

- [ ] Tes `cutoff_tests`: `prepare` menulis snapshot draf dengan baris `BasePay`, `UnpaidLeave`, `Overtime`, `Reimbursement` (jumlah positif, sumber = id klaim), `CashAdvance` (negatif, sumber = id cicilan); cicilan melebihi `deduction_cap` tidak dipotong dan membuka pengecualian `deduction_failed`; `lock` oleh penyusun ditolak `SamePerson`; `lock` dengan cuti menunggu ditolak `Blocked`; setelah `lock`, mencatat gaji baru dan menyetujui lembur tidak mengubah baris snapshot (bandingkan baris sebelum dan sesudah); `prepare` ulang pada periode terkunci ditolak `AlreadyFinal`; klaim yang terikat periode tidak masuk periode lain.
- [ ] Tes `bridge_tests`: `export` dua kali memberi baris yang sama (satu baris `payroll_exports`); `acknowledge` dengan total lain menghasilkan pengecualian `export_mismatch` dan periode tetap `Exported`; dengan total sama menjadi `Acknowledged`, klaim `Paid`, cicilan `Deducted`; pengakuan dengan referensi sama diulang tidak menulis ulang; `reopen` tanpa alasan ditolak `NeedsReason`; `reopen` melepas klaim dan cicilan, menaikkan versi, menandai snapshot lama `superseded`; kunci lagi memberi snapshot versi 2 dan klaim terikat tepat sekali.
- [ ] Implementasi: tiap mutation satu transaksi dengan kunci per tenant dan periode, audit `payroll.{cutoff_prepared,cutoff_locked,cutoff_exported,cutoff_acknowledged,cutoff_reopened,exception_resolved}`, peristiwa outbox `hrms.payroll.cutoff_locked.v1`, `cutoff_exported.v1` (berisi kunci idempoten, sidik, total; tanpa baris per orang), `cutoff_acknowledged.v1`, `cutoff_reopened.v1`, dan `hrms.payroll.deduction_reconciled.v1`.
- [ ] Jalankan: `cargo test payroll`; lulus.

### Task 9: HTTP, halaman HR, rincian karyawan, laporan

**Files:**
- Modify: `delivery/http/{handlers.rs,requests.rs,responses.rs}`, `src/routes/web.rs`
- Create handler: `payroll_cutoffs` (show, store=pratinjau), `payroll_locks` (store), `payroll_exports` (store; yang lama `show` CSV simulasi tetap), `payroll_acknowledgements` (store), `payroll_reopenings` (store), `payroll_exceptions` (update), `payslips` (index, show), `payroll_reports` (index)
- Create: `resources/js/domains/payroll/pages/payroll/{Cutoff.vue,Reports.vue}`, `resources/js/domains/payroll/pages/payslips/Index.vue`, entri di `resources/js/pages/`; komponen `ReadinessChecklist.vue`, `SnapshotTable.vue`, `ExceptionList.vue`; perbarui `Index.vue` dengan tautan ke periode
- Modify: `AppLayout.vue`, `labels.ts`, dokumen §10, README Task 007 (status, yang sudah ada, yang belum: EWA, pajak, API bearer)

- [ ] Tes alur HTTP: pratinjau tanpa `payroll.manage` 403; kunci tanpa `payroll.lock` 403; alur penuh pratinjau → kunci (akun kedua) → ekspor → pengakuan; buka kembali tanpa `payroll.reopen` 403; karyawan melihat rincian miliknya hanya setelah `Exported`, tidak milik orang lain (404), dan pembukaan menulis `payroll_slip_views` dan audit.
- [ ] Tes halaman: keempat keadaan; tombol Kunci dinonaktifkan bila ada penghalang dan menampilkan alasannya; panduan menyebut bahwa ini bukan slip gaji.
- [ ] Gerbang fase penuh; migrasi tenant dev dijalankan; periksa database tes bersih.

---

## Pemeriksaan diri

- Cakupan spec: R1–R7 Task 1–4; K1–K6 Task 5–6 (K6 peringatan di `readiness`, Task 8); P1–P8 Task 7–8; P9–P10 Task 9. EWA dan pajak sengaja di luar (spec §6).
- Konsistensi nama: `attach_to_cutoff`, `detach_from_cutoff`, `settle_cutoff` sama di Task 3, 6, 8.
