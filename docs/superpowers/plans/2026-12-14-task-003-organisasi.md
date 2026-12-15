# Task 003 — Organisasi dan Siklus Hidup: Rencana Implementasi

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans (dikerjakan sendiri, inline). Langkah memakai checkbox.

**Goal:** Struktur organisasi, garis atasan bertanggal efektif, perubahan kerja yang disetujui orang kedua, dan offboarding.

**Architecture:** `organization` memiliki master (departemen, jabatan), garis atasan, delegasi, dan rute persetujuan; ia tidak bergantung pada domain lain dan mendapat data orang lewat port `People` yang diimplementasikan `employees` dan diikat di `src/app.rs`. `employees` memakai kontrak publik `organization`; perubahan kerja tetap di `employees`, ditambah jenis, cabang, atasan, dan persetujuan.

**Spec:** `docs/TASKS/03_Organisasi_dan_Siklus_Hidup_003/README.md`

## Global Constraints

- Tabel tenant baru di `database/tenant/`, ber-`tenant_id`, tanpa mengubah berkas yang sudah dijalankan; lalu `tenants:migrate pt-sinergi-abadi-sentosa`, lalu daftarkan di `src/shared/tenancy/runtime.rs`.
- Handler tanpa query/transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- Setiap mutation: audit, event, idempotency, transaksi → tabel §10 dokumen arsitektur.
- UI Indonesia, hanya komponen shadcn-vue, `PageHeader` dengan `guide`, state pending/kosong/error/tanpa izin beserta tesnya.
- Perusahaan dan cabang milik platform: HRMS hanya `SELECT`.

## Keputusan

Dari pengguna: (1) role HRMS diberi `SELECT` pada `core.companies`, `core.branches`; (2) persetujuan dua orang: pengaju tidak boleh memutuskan.

Keputusan saya, bisa dikoreksi:

- Penempatan sekarang = teks `department`/`position` pada karyawan (nama dari master) + `branch_id`/`branch`; riwayatnya `employment_changes`. Ganti nama master ikut mengganti teks karyawan.
- Tenant **memakai struktur** bila punya departemen atau jabatan. Saat itu, departemen/jabatan yang sudah terisi dan status Berhenti hanya berubah lewat perubahan kerja; isian pertama tetap boleh langsung.
- Penyetuju butuh `employees.update`, bukan pengaju, dan bukan karyawan yang diubah.
- Garis atasan juga butuh persetujuan; delegasi tidak (sementara, bukan perubahan struktur).
- Prorata: tanggal efektif bukan tanggal 1 (periode gaji dianggap bulan kalender sampai Task 007).
- Rute persetujuan: dua tingkat atasan utama; delegasi aktif menggantikan.
- Pengingat kontrak/percobaan H-90/60/30/14/7/1 (gabungan Task 003 dan PRD), juga ke atasan langsung yang punya akun.
- "Site" dan "employment policy" tidak didefinisikan spesifikasi; dicatat sebagai belum ada.

## Review Focus

1. Dua garis atasan disetujui bersamaan membentuk siklus → persetujuan kedua ditolak (Task 3).
2. Garis atasan bertanggal depan lalu garis baru bertanggal sebelum itu → tidak tumpang tindih, tidak siklus di tanggal mana pun (Task 3).
3. Perubahan disetujui setelah tanggal efektifnya lewat → langsung diterapkan sekali (Task 5).
4. Persetujuan kedua atas perubahan yang sudah diputuskan → ditolak, tanpa tulisan (Task 5).
5. Departemen yang diarsipkan atau id master milik tenant lain di form → ditolak (Task 2, 5).

## Tasks

### Task 1: Baca cabang dari platform

**Files:** `../SSO-AUTH/src/tenancy/provisioner.rs` (+tes di `../SSO-AUTH/tests/tenant_isolation.rs`), `src/testing/mod.rs` (skema `core` pada database tes), `src/domains/organization/{mod.rs,domain/,application/ports.rs,infrastructure/postgres_place_repository.rs,tests/repository_tests.rs}`.

**Produces:** `organization::Branch { id: u64, company: String, name: String }`; `PlaceRepository::branches(&self) -> Result<Vec<Branch>>` (perusahaan yang diarsipkan tidak ikut).

- [ ] Tes SSO: role `hrms` bisa `SELECT core.branches`, tidak bisa `INSERT`; capability lain tidak bisa. Lihat gagal.
- [ ] Tambah grant untuk capability `hrms` setelah `grant_role`. Lulus.
- [ ] Tes HRMS: `branches()` di dalam `tenancy::run` mengembalikan cabang tenant itu saja. Lihat gagal, implementasikan, lulus.

### Task 2: Master departemen dan jabatan

**Files:** migrasi `..._create_departments_table.rs`, `..._create_positions_table.rs`; `organization` (domain, repositories, `postgres_structure_repository.rs`, `tenant_journal.rs`, services `manage_structure.rs`, delivery); `employees/infrastructure/org_people.rs`; `src/app.rs`; `resources/js/domains/organization/**`; `resources/js/pages/organization/Index.vue`; `AppLayout.vue`.

**Produces:**
- `Department { id, code, name, parent_id: Option<u64>, archived: bool }`, `Position { id, code, title, level: i64, department_id: Option<u64>, quota: Option<i64>, archived: bool }`
- `Person { id, number, name, department, position, branch: Option<String>, account_sub: Option<String>, has_left: bool }`
- `trait People { all(scope); rename_department(tenant, from, to); rename_position(tenant, from, to) }`
- `manage_structure::{save_department, archive_department, save_position, archive_position, uses_structure(ports, scope) -> bool}`
- Route: `GET /organization`, `POST|PUT|DELETE /organization/departments[/{id}]`, idem `/organization/positions`.

- [ ] Tes: simpan departemen berinduk; induk yang membentuk lingkaran ditolak; kode ganda ditolak; arsip ditolak bila masih punya anak aktif atau karyawan; ganti nama mengganti teks karyawan; tanpa `employees.update` 403; audit + event `hrms.organization.changed.v1`.
- [ ] Implementasi, migrasikan tenant lokal, tambah guard, halaman + tes SSR (kosong, isi, tanpa izin, error form).

### Task 3: Garis atasan, delegasi, rute persetujuan

**Files:** migrasi `..._create_reporting_lines_table.rs`, `..._create_approval_delegations_table.rs`; `organization` domain `reporting.rs` (murni), services `manage_reporting.rs`, `manage_delegations.rs`.

**Produces:**
- `LineKind {Primary, Matrix}`, `Approval {Pending, Approved, Rejected}`
- `ReportingLine { id, employee_id, manager_id, kind, effective_from, effective_to: Option<Date>, reason, recorded_by_sub, approval, prorate }`
- `would_cycle(lines, employee_id, manager_id, from) -> bool`
- `route(lines, delegations, people, employee_id, date) -> Route { steps: Vec<RouteStep{employee_id, standing_in_for: Option<u64>}>, problems: Vec<RouteProblem> }`, `RouteProblem {NoManager, ManagerLeft, NoAccount, Cycle}`
- `manage_reporting::{propose, decide(ports, tenant, actor, id, approve, note) -> Result<Result<(), Refusal>>, add_approved, end, pending, lines, route_for}`

- [ ] Tes domain: siklus langsung, tidak langsung, dan hanya pada tanggal depan; atasan diri sendiri; rute dua tingkat, delegasi aktif, tiap problem.
- [ ] Tes layanan: usul lalu setuju oleh orang lain menutup garis lama sehari sebelumnya; pengaju/karyawan ybs tidak bisa memutuskan; keputusan kedua ditolak; dua usulan yang bersama membentuk siklus: yang kedua ditolak (kunci per tenant); delegasi ke diri sendiri, tumpang tindih, atau orang yang sudah keluar ditolak.

### Task 4: Bagan, laporan, Tim saya

**Files:** services `report_organization.rs`; halaman `organization/{Chart,Reports}.vue`, `team/Index.vue`; nav.

**Produces:** `GET /organization/chart?date=`, `POST /organization/reporting-lines`, `PUT /organization/reporting-lines/{id}` (akhiri), `GET /organization/reports?date=&employee=`, `GET /team`, `POST /team/delegations`, `DELETE /team/delegations/{id}`.

- [ ] Tes: bagan pada tanggal; span of control; headcount dan lowongan per jabatan; manajer matriks; pengecualian rute; "Tim saya" hanya bawahan sendiri, tanpa tautan karyawan tampil keadaan kosong.

### Task 5: Perubahan kerja dengan persetujuan

**Files:** migrasi `..._add_movement_to_employment_changes_table.rs`, `..._add_branch_to_employees_table.rs`; `employees` domain/employment.rs, services `manage_employment.rs`, halaman `employment-approvals/Index.vue`, `EmploymentCard.vue`.

**Produces:**
- `Movement {Placement, Renewal, Permanent, Promotion, Mutation, Demotion, Termination, Resignation, Correction}`
- `EmploymentTerms` + `movement`, `branch_id: Option<u64>`, `branch: Option<String>`, `manager_id: Option<u64>`
- `EmploymentChange` + `approval`, `prorate`, `route: Option<Value>`
- `manage_employment::{record (menjadi usulan), decide(ports, tenant, actor, id, approve, note) -> Result<Result<(), DecisionRefusal>>}`
- `GET /employment-approvals`, `PUT /employment-approvals/{change}`, `PUT /employment-approvals/reporting-lines/{line}`
- Event `hrms.employee.movement.v1 {employee_id, employee_number, movement, effective_date, prorate, affects_salary}`

- [ ] Tes: usulan tidak mengubah data; disetujui → diterapkan pada tanggalnya; ditolak tidak pernah diterapkan; terminasi mengubah status; atasan baru menjadi garis disetujui; snapshot rute tersimpan; prorata; keputusan ganda dan oleh pengaju ditolak. Perbarui tes Task 002 yang mengandalkan penerapan langsung.

### Task 6: Edit langsung saat struktur dipakai

- [ ] Tes: form, API `PATCH`, dan import menolak mengganti departemen/jabatan terisi atau memberhentikan; isian pertama dan tenant tanpa struktur tetap seperti dulu. Implementasi sebagai kebijakan domain dipakai `update_employee` dan `import_employees`; form karyawan memakai `OptionSelect` master.

### Task 7: Offboarding

**Files:** migrasi `..._create_offboarding_ticks_table.rs`; services `manage_offboarding.rs`; `OffboardingCard.vue`.

**Produces:** `GET` di halaman karyawan; `POST|DELETE /employees/{id}/offboarding/{item}`; item turunan `assets`, `access`, `reports`; item manual `payroll`, `handover`, `retention`.

- [ ] Tes: daftar muncul untuk yang keluar; turunan mengikuti data; centang manual tercatat siapa dan kapan; perubahan kerja terminasi/resign yang diterapkan mencabut akses.

### Task 8: Pengingat dan keputusan kontrak

- [ ] Tes: kontrak diingatkan H-90/60/30/14/7/1; dokumen tetap seperti dulu; atasan langsung berakun ikut menerima; laporan menunjukkan penanggung jawab, "sudah diputuskan", dan tombol Perpanjang/Akhiri.

### Task 9: Dokumen dan verifikasi

- [ ] `Domain_Modular_Architecture.md` (§10, port `People`), README Task 003 (status, catatan operator, belum ada), OpenAPI, `tenancy-operations` bila perlu.
- [ ] `cargo fmt`, `clippy`, `cargo test`, `npm test|check|types:check|build`, SSO `cargo test --no-fail-fast`, `tenants:migrate`, hapus database tes.
- [ ] Review menyeluruh oleh agen baru atas diff; perbaiki temuan penting.
