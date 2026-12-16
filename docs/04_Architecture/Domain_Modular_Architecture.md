# Domain-Modular Architecture

Status: **canonical target architecture**  
Tanggal: 2026-12-13  
Scope: backend Rust/Laravel for Rust dan frontend Inertia/Vue/TypeScript

Dokumen ini menetapkan arsitektur domain-first untuk menjaga scalability dan maintainability HRMS. Satu domain menjadi unit vertical slice dari route sampai database adapter dan dari frontend page sampai type/API client.

## 1. Hasil pemeriksaan struktur saat ini

### Backend saat ini

Runtime saat ini masih memakai folder horizontal:

```text
src/http/handlers/*.rs
src/actions/*.rs
src/models/*.rs
src/tenancy.rs
```

Contoh employee handler secara langsung mengimpor permission, audit, linking, workspace, model, melakukan query, transaction, mapping Inertia view, dan business decision dalam satu module. Import action juga langsung mengimpor model, transaction, linking, dan audit. Ini bekerja untuk MVP, tetapi membuat boundary domain dan application use case sulit terlihat.

Temuan penting:

- `src/http/handlers/employees.rs` langsung memakai `Employee::filtered`, `create!`, `update!`, `db::transaction`, `linking`, dan `audit`.
- `src/actions/employee_import.rs` memuat parsing, validation, deduplication, persistence, linking, transaction, dan audit dalam satu action.
- `src/models/employee.rs` menggabungkan persistence model, filter/query, form input, dan status domain.
- `src/actions/access.rs`, `src/http/workspace.rs`, dan `src/tenancy.rs` adalah cross-cutting foundation yang belum dipisahkan dari domain delivery contract.

### Frontend saat ini

Frontend sudah mengelompokkan page employee pada `pages/employees`, tetapi domain boundary belum konsisten:

```text
resources/js/components/EmployeeTable.vue
resources/js/components/EmployeeStats.vue
resources/js/pages/employees/*.vue
resources/js/types/index.ts
```

Employee-specific components masih berada di global `components`, sedangkan `Employee`, `Permission`, `Role`, dan page contracts berada di global `types/index.ts`. UI primitives memang tepat berada di shared library, tetapi feature components, composables, API client, schemas, dan types sebaiknya mengikuti domain.

## 2. Prinsip target

1. **Domain adalah unit organisasi utama.** Backend dan frontend memakai nama domain yang sama.
2. **Handler/controller tipis.** Handler hanya autentikasi, parsing DTO, memanggil service, dan memetakan response/error.
3. **Service/application use case memegang orkestrasi.** Service menjalankan policy, authorization intent, transaction boundary, event/outbox, dan koordinasi repository.
4. **Repository memegang persistence.** Query SQL/ORM, pagination, locking, eager loading, dan database-specific detail tidak bocor ke handler atau domain policy.
5. **Domain rules tidak bergantung pada HTTP, Inertia, Vue, SSO client, atau database driver.** Domain menerima value object/command dan mengembalikan domain result/error.
6. **Repository interface didefinisikan dekat application/domain.** Implementasi PostgreSQL berada di infrastructure; test memakai in-memory/fake repository bila sesuai.
7. **Cross-cutting tetap shared.** Auth, tenancy, errors, audit, events, pagination, file storage, notification, clock, and observability tidak diduplikasi dalam domain.
8. **Tidak ada generic repository besar.** Repository harus mencerminkan aggregate/use case sehingga query dapat dioptimalkan dan diuji.
9. **SSO-AUTH tetap boundary.** Identity, tenant membership, app access, provisioning, dan database lifecycle tidak dipindahkan menjadi domain HRMS lokal.
10. **Vertical slice lebih penting daripada folder kosmetik.** Perubahan satu domain idealnya dapat ditelusuri dari route → service → repository → event → frontend page/type/test.

## 3. Target backend layout

```text
src/
├── app.rs
├── main.rs
├── routes/
│   ├── mod.rs
│   ├── web.rs
│   └── api.rs                # API sistem lain, dan `devices` untuk mesin absensi (/iclock)
├── shared/
│   ├── auth/                 # SSO verification, permission context
│   ├── tenancy/              # TenantContext, scoped connection adapter
│   ├── database/             # central/tenant connection and transaction ports
│   ├── errors/               # AppError, validation/error response mapping
│   ├── audit/                # append-only audit event writer
│   ├── events/               # outbox/inbox, event envelope, idempotency
│   ├── files/                # secure object references and retention
│   ├── notifications/        # delivery/retry/DLQ
│   └── pagination/           # shared pagination primitives
├── domains/
│   ├── employees/
│   │   ├── mod.rs
│   │   ├── delivery/http/    # handlers, request/response DTOs
│   │   ├── application/     # services/use cases/commands
│   │   ├── domain/           # entities, value objects, policies, repository ports
│   │   ├── infrastructure/  # PostgreSQL repositories, mappers
│   │   └── tests/
│   ├── organization/
│   ├── attendance/
│   ├── leave/
│   ├── overtime/
│   ├── approvals/
│   ├── payroll/
│   ├── reimbursement/
│   ├── cash_advance/
│   ├── earned_wage/
│   ├── ats/
│   ├── performance/
│   ├── lms/
│   ├── analytics/
│   ├── integrations/
│   └── statutory/
└── testing/
crates/
└── attendance-connector/     # binari terpisah di komputer kantor; tidak memakai kode domain
```

### 3.1 Domain module contract

Contoh domain employee:

```text
domains/employees/
├── delivery/http/
│   ├── handlers.rs
│   ├── requests.rs
│   └── responses.rs
├── application/
│   ├── services/
│   │   ├── create_employee.rs
│   │   ├── update_employee.rs
│   │   ├── import_employees.rs
│   │   ├── export_employees.rs
│   │   └── link_account.rs
│   ├── commands.rs
│   └── ports.rs
├── domain/
│   ├── employee.rs
│   ├── employment.rs
│   ├── policies.rs
│   ├── errors.rs
│   └── repositories.rs
├── infrastructure/
│   ├── postgres_employee_repository.rs
│   ├── postgres_document_repository.rs
│   └── mappers.rs
└── tests/
    ├── service_tests.rs
    └── repository_tests.rs
```

Rules:

- `delivery/http` tidak membuat query dan tidak menjalankan business transaction.
- `application/services` tidak mengembalikan Inertia `Page`; gunakan output DTO/use-case result.
- `domain` tidak mengimpor `laravel::http`, `laravel::inertia`, `sso_sas`, atau PostgreSQL driver.
- `domain/repositories.rs` berisi trait/port; `infrastructure` mengimplementasikannya.
- Model framework/ORM boleh dipakai di infrastructure mapper, bukan sebagai contract frontend atau domain policy.
- Service menjadi tempat unit-of-work: repository write + audit + outbox berada dalam transaction yang sama jika database mendukung.
- Repository method harus spesifik, misalnya `find_scoped`, `list_page`, `save`, `find_by_employee_number`; hindari `Repository::query(&str)`.

### 3.2 Cross-cutting tenancy rule

Route middleware memilih `Workspace`; service dipanggil di dalam `tenancy::run`. Repository tenant tidak menerima tenant dari body request, melainkan menerima `TenantScope` yang sudah diverifikasi. Repository central memakai port/connection central secara eksplisit.

**Tanggal dan jam setempat tenant.** `tenancy::run` juga membaca zona waktu tenant (`shared/tenancy/zone.rs`, tabel `tenant_settings`, bawaan `Asia/Jakarta`) dan menahannya selama pekerjaan berjalan. Semua tanggal bisnis diturunkan dari satu pintu itu (`tenancy::today()`, `tenancy::date_of(instant)`, `tenancy::stamp(instant)`), bukan dari `laravel::now().date()`; jam yang disimpan tetap UTC. Kecuali kontrak UTC yang disengaja (retensi, kunci idempoten, sidik), domain tidak memanggil `laravel::now().date()` untuk tanggal bisnis. Absensi tetap memakai zona tiap lokasi; zona tenant hanya cadangan (`Zone::fallback()`).

```text
HTTP request
  → SSO Verify + Workspace
  → TenantScope / permission context
  → domain handler
  → application service
  → repository port
  → tenant-scoped PostgreSQL repository
  → audit + outbox
```

Background job wajib membawa `tenant_public_id`, correlation ID, actor/subject bila ada, dan idempotency key. Job tidak boleh mengandalkan task-local context yang diwariskan otomatis.

## 4. Target frontend layout

```text
resources/js/
├── app.ts
├── shared/
│   ├── components/
│   │   ├── ui/               # shadcn-vue primitives only
│   │   ├── layout/           # AppLayout, StandaloneLayout, navigation
│   │   └── feedback/         # Notice, Error, Empty, Loading, ConfirmDialog
│   ├── composables/          # useTheme, useCsrfToken, usePagination, useAsyncState
│   ├── lib/                  # utils, labels, date/number formatting
│   ├── types/                # Auth, Tenant, Permission, shared API/error types
│   └── api/                  # generic request/error/correlation helpers
├── domains/
│   ├── employees/
│   │   ├── pages/            # Index, Create/Edit, Show, Imports
│   │   ├── components/       # EmployeeTable, EmployeeStats, EmployeeForm
│   │   ├── composables/      # useEmployeeFilters, useEmployeeActions
│   │   ├── api/              # employee request functions/route builders
│   │   ├── types/            # Employee, EmployeeFilters, EmployeeStatus
│   │   └── schemas/          # client display/form schemas only
│   ├── organization/
│   ├── attendance/
│   ├── leave/
│   ├── overtime/
│   ├── approvals/
│   ├── payroll/
│   ├── reimbursement/
│   ├── cash-advance/
│   ├── earned-wage/
│   ├── ats/
│   ├── performance/
│   ├── lms/
│   ├── analytics/
│   ├── integrations/
│   └── statutory/
└── pages/                    # optional app-level landing/error only
```

Rules:

- Domain page boleh memakai shared UI primitive, shared layout, shared auth type, dan shared utility.
- Domain page tidak mengimpor component/type dari domain lain secara langsung; gunakan shared contract atau domain event/page boundary.
- `components/ui` tidak boleh berisi employee/attendance/payroll business logic.
- Domain API client tidak menyimpan secret; session/auth tetap dikelola server/Inertia.
- Domain types dibedakan dari backend persistence model jika bentuk response berbeda.
- Route strings dan form field names sebaiknya dikelola domain `api/routes.ts` agar tidak tersebar di template.
- Loading, empty, error, permission denied, stale/pending state harus menjadi bagian page contract.

## 5. Domain ownership map

| Domain | Backend ownership | Frontend ownership | Primary contract |
|---|---|---|---|
| Platform/Tenancy | `shared/auth`, `shared/tenancy`, workspace | `shared/layout`, workspace/auth | SSO-AUTH + `/context` |
| Employees | employee aggregate, import/export, linking | employees pages/components/types/api | `/employees*` |
| Organization | department, position, reporting, effective history | organization pages/components | org graph/events |
| Attendance | punches, roster, geofence, correction | attendance pages/mobile flows | `/attendance/*` |
| Leave | policies, ledger, requests | leave pages/balance/calendar | `/time-off/*` |
| Overtime | rule/calculation/request | overtime pages/approval | `/overtime/*` |
| Approvals | workflow, delegation, actions | approval inbox/action cards | workflow contract |
| Payroll | cutoff, snapshot, export | payroll readiness/payslip | `/payroll-sync/*` |
| Reimbursement/Cash Advance | claim/loan/installment | ESS finance pages | domain APIs/events |
| Earned Wage | withdrawal, consent, policy, provider port, exposure | ESS withdrawal page, settings, exceptions, exposure report | `/earned-wage/*` |
| ATS/Onboarding | requisition (dan persetujuannya lewat `approvals`), candidate, pipeline tahap dan lamaran, wawancara, scorecard, talent pool, offer, konversi, tugas onboarding | recruiting/onboarding pages | ATS/integration events (`hrms.ats.*.v1`) |
| Performance/LMS | cycles/goals/reviews/courses | review/learning pages | domain APIs/events |
| Analytics/Integrations | metrics/reports/outbox/webhook/audit | dashboards/report builder/integration status | `/reports/*`, webhooks |

## 6. Mapping dari struktur saat ini

Migration dilakukan bertahap, tidak dengan big-bang rename.

| Current | Target | Aturan migrasi |
|---|---|---|
| `src/http/handlers/employees.rs` | `domains/employees/delivery/http/handlers.rs` | Sisakan parsing/auth/response mapping; pindahkan use case ke service. |
| `src/actions/employee_import.rs` | `domains/employees/application/services/import_employees.rs` | Pisahkan file parsing, validation policy, repository write, audit/outbox. |
| `src/actions/employee_export.rs` | `domains/employees/application/services/export_employees.rs` | Field allowlist/purpose/scope di service; serialization di infrastructure/presenter. |
| `src/actions/linking.rs` | `domains/employees/application/services/link_account.rs` | SSO/user lookup melalui repository ports; account event tetap shared integration. |
| `src/models/employee.rs` | `domains/employees/domain` + `infrastructure` | Pisahkan entity/value object dari ORM record dan form DTO. |
| `src/actions/access.rs` | `shared/auth` + domain policy | SSO app access shared; operational permission tetap domain capability. |
| `src/actions/audit.rs` | `shared/audit` | Audit writer generic; domain mengirim typed audit subject/action. |
| `src/http/workspace.rs` | `shared/tenancy/workspace.rs` | Workspace hanya context/authorization boundary. |
| `src/tenancy.rs` | `shared/tenancy/runtime.rs` | Runtime scoped connection tetap satu pintu. |
| `resources/js/pages/employees/*` | `resources/js/domains/employees/pages/*` | Pindahkan page dan update alias/import. |
| `resources/js/components/Employee*.vue` | `resources/js/domains/employees/components/*` | Jangan biarkan domain component di global components. |
| `resources/js/types/index.ts` | `shared/types` + `domains/*/types` | Auth/paginator shared; employee types domain-owned. |
| `resources/js/components/ui/*` | `shared/components/ui/*` | Tetap shared primitive; jangan dipindahkan ke domain. |

## 7. Testing dan quality gates

Backend setiap domain:

- domain policy unit tests tanpa framework/database;
- service tests dengan fake repository dan fake clock/event publisher;
- repository integration tests terhadap tenant PostgreSQL;
- handler/API tests untuk auth, scope, validation, error envelope, idempotency;
- isolation tests untuk tenant/company/branch dan background jobs.

Frontend setiap domain:

- typecheck dan build boundary;
- page/component tests untuk loading, empty, error, permission, mobile state;
- form validation and optimistic/pending state tests;
- route/API contract tests against OpenAPI;
- accessibility and responsive visual checks.

Lint rule architecture:

- handler tidak boleh mengimpor repository implementation langsung;
- domain tidak boleh mengimpor HTTP/Inertia/Vue/SSO client;
- frontend domain tidak boleh mengimpor file domain lain kecuali public contract;
- shared tidak boleh mengimpor domain;
- import cycle antar-domain harus ditolak;
- setiap domain mutation wajib memiliki audit decision dan event/idempotency decision.

## 8. Migration roadmap

1. Buat `shared` boundary dan `domains/employees` façade tanpa mengubah route URL.
2. Pindahkan employee types/components/pages frontend; pertahankan route Inertia yang sama.
3. Ekstrak `EmployeeRepository` dan `EmployeeService` dari handler dengan contract tests.
4. Pindahkan import/export/linking menjadi employee use case services.
5. Pisahkan shared auth/tenancy/audit dari domain employee.
6. Terapkan pola yang sama ke organization, attendance, leave, overtime, approval, payroll, dan domain berikutnya.
7. Tambahkan architecture lint/checklist pada setiap task dossier dan review dependency graph.
8. Hapus module lama hanya setelah caller graph kosong dan integration tests lulus.

## 9. Acceptance architecture

Arsitektur dianggap diterapkan jika:

- handler/controller domain tidak mengandung business transaction/query orchestration;
- setiap domain memiliki service use cases, repository port/implementation, DTO/mapper, tests, dan event/audit decision;
- frontend setiap domain memiliki pages, components, composables/api, types/schemas yang tidak tersebar global;
- shared layer hanya memuat cross-cutting concern;
- perubahan employee dapat ditelusuri end-to-end tanpa melompat acak antar folder;
- dependency/cycle check, backend tests, frontend typecheck/build, tenant isolation, dan API contract tests lulus.

## 10. Status penerapan (2026-12-14)

Struktur backend (§3) dan frontend (§4) sudah diterapkan, termasuk folder semua domain. Aturan struktur dan dependency dijalankan oleh `src/testing/architecture_tests.rs` dan `resources/js/architecture.test.ts`; berkas di luar pohon membuat tes gagal. §1 dan kolom "Current" pada §6 menggambarkan keadaan sebelum migrasi.

Domain yang berisi kode: `employees` (karyawan, identitas dan pembayaran, riwayat kepegawaian, aset, dokumen, tanda tangan dokumen, laporan, rekonsiliasi, import/export, tautan akun, akses login, izin) `organization` (departemen, jabatan, garis atasan, delegasi, rute persetujuan, bagan dan laporan), `attendance` (lokasi, shift, roster, absen, koreksi, laporan, hari kerja dan libur), `leave` (jenis cuti, saldo, pengajuan), `overtime` (pengajuan dan upah jam lembur), `approvals` (giliran persetujuan cuti dan lembur: atasan, kepala departemen, HR, Finance, dengan pemeriksaan dan riwayat), `reimbursement` (kategori, klaim, plafon, struk, persetujuan sebagian, usulan dari pembaca struk), `cash_advance` (kasbon, bunga flat, jadwal cicilan, aturan), `payroll` (gaji, simulasi, periode payroll yang dikunci dan diserahkan ke Finance, rincian gaji karyawan, laporan, selisih dengan pengakuan akuntansi), `integrations` (titik akuntansi tenant, pengiriman bertanda tangan dengan percobaan ulang, antrean gagal, panggilan keluar bertanda tangan, pembaca struk) `earned_wage` (penarikan upah lebih awal: aturan, persetujuan, batas, penyedia, pelunasan lewat payroll, eksposur) `statutory` (tarif BPJS, PPh 21, dan THR berlaku sejak tanggal tertentu, status BPJS dan pajak karyawan, peristiwa THR, data bukti potong) `analytics` (dashboard dan daftar Mulai di sini), dan `ats` (Fase A1: permintaan tenaga kerja dengan persetujuan dan kendali jumlah; Fase A2a: kandidat, persetujuan data, CV, dan impor; Fase A2b: pipeline per permintaan, wawancara, scorecard, dan talent pool; Fase A3: offer dengan persetujuan kedua di atas anggaran, surat, dan kedaluwarsa; konversi dan onboarding belum ada). Domain lain baru kerangka kosong.

### Penjabaran dari rancangan

| Penjabaran | Alasan |
|---|---|
| Modul domain dideklarasikan seluruhnya di `domains/<domain>/mod.rs`; tidak ada `mod.rs` lain di bawahnya | Folder berisi persis yang digambar §3.1 |
| `handlers.rs` satu berkas, satu `pub mod` per resource | Tetap resource-oriented sesuai `AGENTS.md` |
| `employees` punya berkas di luar contoh §3.1 (`delete_employee`, `browse_employees`, `manage_access`, `manage_permissions`, `jobs`, adapter lain) | §3.1 adalah contoh; berkas ini berisi use case dan port nyata |
| Tes berada di `domains/<domain>/tests/` dan `shared/<modul>/tests/`, dikompilasi sebagai modul crate | Tes dekat dengan yang diuji; tidak ada `tests/` di root |
| `lib.rs` ada di samping `main.rs` | Diperlukan Rust |
| Penyetuju diberi tahu lewat `shared/notifications` (pemegang permission dicari di `shared/auth/access.rs`); tiap domain memanggilnya lewat port `Notices` miliknya | Satu cara mencari pemegang permission untuk semua domain |
| Lonceng notifikasi ada di `shared/notifications` dan halamannya `resources/js/pages/Notifications.vue` | Milik semua domain; domain menitipkan notifikasi lewat port-nya |
| Tanda tangan elektronik lewat port `SignatureProvider`; satu-satunya adapter `infrastructure/simulated_signatures.rs` (provider `simulasi`), yang bukan tanda tangan tersertifikasi dan diberi tanda itu di halaman | Penyedia tersertifikasi belum dipilih; adapter baru menggantikannya tanpa mengubah use case |
| Halaman domain punya entri `.vue` di `resources/js/pages/` | Framework (`component()` pada tes, preload di `app.html`) mencari halaman di sana |
| `#[job(name = "app::jobs::RevokeAccess")]` | Job yang sudah antre tetap dikenali |
| Paginator, `laravel::Result` dan derive `Enum` dipakai di layer domain | Tidak membawa HTTP, Inertia, SSO, atau driver database |
| `organization` tidak bergantung pada domain lain; data orang didapat lewat port `People` yang diimplementasikan `employees/infrastructure/org_people.rs` dan diikat di `src/app.rs` | Arah dependensi tetap satu: `employees` memakai `organization` |
| Perubahan kerja (jenis, cabang, atasan, persetujuan) tetap di `employees`; garis atasan milik `organization` | Persetujuan perubahan yang menyebut atasan menambah garis atasan dalam transaksi yang sama |
| Cabang dibaca dari `core.companies` dan `core.branches` (hanya `SELECT`, diberikan SSO-AUTH) | Master perusahaan dan cabang milik platform, tidak disalin |
| `attendance` memakai `organization` lewat akarnya (orang, atasan, rute); akun dan lonceng lewat port `Outreach`, berkas lewat port `PrivateFiles` | Arah dependensi tetap satu |
| Ketukan absen tidak pernah diubah; hasil harian dihitung dari ketukan, roster, dan koreksi yang disetujui | Riwayat utuh; koreksi tidak menimpa data asli |
| Enkripsi berkas pindah ke `shared/files/vault.rs` | Dipakai dokumen karyawan, selfie, dan bukti koreksi |
| Pembacaan `Idempotency-Key` pindah ke `shared/events/idempotency.rs` | API dua domain memakainya |
| `analytics/application/services/get_started.rs` membaca `employees`, `attendance`, dan `organization` lewat akarnya | Langkah memulai dihitung dari data ketiganya; tidak ada tabel baru |
| Tur halaman ada di `shared` (`composables/useTour.ts`, `components/layout/PageTour.vue`); tiap halaman menyebut langkahnya di `guide.tour` dan menandai sasarannya dengan `data-tour` | Satu mesin tur untuk semua domain; `tour.test.ts` gagal bila halaman tanpa tur atau sasarannya tidak ada |
| `approvals` tidak tahu aturan cuti atau lembur: `leave` dan `overtime` mengajukan, membatalkan, dan memutuskan lewat akarnya di dalam transaksinya sendiri, lalu memperbarui barisnya | Workflow tidak mengambil alih aturan domain asal |
| `reimbursement` memakai `approvals` dan `organization` lewat akarnya, dan tidak mengenal `payroll`; `payroll` mengikat klaim ke periodenya lewat `attach_to_cutoff`, `detach_from_cutoff`, `settle_cutoff`, dan `reverse_cutoff` (klaim dibayar kembali disetujui saat periode dibuka lagi) | Satu arah: `payroll` bergantung pada `reimbursement` |
| `cash_advance` memakai `approvals` dan `organization` lewat akarnya, dan tidak mengenal `payroll`: gaji ditanyakan lewat port `Wages` yang dilayani `payroll` dan didaftarkan di `src/app.rs`; `payroll` mengikat cicilan ke periodenya lewat `due`, `attach_to_cutoff`, `fail_in_cutoff`, `detach_from_cutoff`, `deduct_cutoff`, dan `reverse_cutoff` (cicilan dipotong kembali terjadwal, kasbon lunas kembali berjalan) | Satu arah: `payroll` bergantung pada `cash_advance` |
| `statutory` memakai `employees`, `organization`, dan `attendance` (hanya `Zone`, untuk tanggal hari ini) lewat akarnya (profil pajak karyawan: status PTKP, NPWP atau NIK, tanggal masuk dan keluar) dan tidak mengenal `payroll`: yang dibutuhkan dari gaji (upah dasar, bruto bulan itu, akumulasi tahun berjalan) diberikan `payroll` sebagai masukan fungsi `assess`; `payroll` memakai `statutory` lewat akarnya di `payroll/infrastructure/statutory_rules.rs` | Satu arah: `payroll` bergantung pada `statutory` |
| `integrations` tidak mengenal `payroll`: hasil akhir sebuah pengiriman diberi tahu lewat port `Outcomes` milik `integrations`, diimplementasikan `payroll/infrastructure/delivery_outcomes.rs` dan diikat di `src/app.rs`; `payroll` memakai `integrations` lewat akarnya (`enqueue`, `delivery_of`, `cancel`) di `payroll/infrastructure/accounting_deliveries.rs` | Satu arah: `payroll` bergantung pada `integrations` |
| `earned_wage` memakai `organization` (orang) dan `integrations` (panggilan keluar bertanda tangan `SignedHttp`) lewat akarnya, dan tidak mengenal `payroll`: upah terakumulasi, cicilan, dan perkiraan BPJS dan PPh 21 ditanyakan lewat port `Accrual` miliknya, diimplementasikan `payroll/infrastructure/figured_accrual.rs` dan diikat di `src/app.rs`; `payroll` memakai `earned_wage` lewat akarnya (`repay_by_payroll`: `due`, `attach`, `fail`, `detach`, `deduct`, `reverse`, `postpone`, `waive`, `unsettled`, `owing`) di `payroll/infrastructure/early_wages.rs` | Satu arah: `payroll` bergantung pada `earned_wage` |
| `reimbursement` memakai `integrations` lewat akarnya (`read_receipt::read`) di `reimbursement/infrastructure/receipt_reader.rs` untuk membaca struk; hasilnya hanya usulan dan tidak pernah mengubah klaim. `integrations` tidak mengenal `reimbursement` | Satu arah: `reimbursement` bergantung pada `integrations` |
| `payroll` hanya membaca `attendance`, `leave`, dan `overtime` lewat akarnya; simulasi dihitung saat halaman dibuka, sedangkan periode yang disusun disimpan sebagai snapshot (`payroll_snapshots`, `payroll_snapshot_lines`) yang dibekukan saat dikunci dan diganti versi baru saat dibuka kembali | Rincian gaji, bukan slip: PPh 21, BPJS, dan THR di luar cakupan |
| `DecisionBar`, `useDecision`, dan `PeoplePicker` pindah ke `shared`; `DecisionBar` menerima `adjustable` (jumlah paling besar yang boleh disetujui) dan `useDecision` mengirim `approved_amount` hanya bila diisi | Dipakai lebih dari satu domain |
| `approvals` menyimpan `adjustable_amount` pada permintaan, yang diisi domain pengaju (reimbursement: jumlah ajuan), tanpa tahu arti jumlahnya; jawaban tetap diputuskan domain pemilik lewat `request-decisions` | Mesin persetujuan tidak bergantung pada reimbursement; yang menentukan sah tidaknya jumlah adalah `reimbursement` |
| `attendance` membaca cuti yang disetujui lewat port `TimeOff` milik `attendance`, diimplementasikan `leave/infrastructure/time_off.rs` dan diikat di `src/app.rs` | `leave` sudah bergantung pada `attendance` |
| `organization` membaca cut-off payroll lewat port `PayCalendar` miliknya, diimplementasikan `payroll/infrastructure/pay_calendar.rs` dan diikat di `src/app.rs` | `payroll` sudah bergantung pada `organization` |
| Log akses data rahasia milik `employees` mengenali nama aksi audit domain lain (`SENSITIVE_ELSEWHERE`), tanpa mengimpornya | Hanya nama yang dibagi; pencatatannya tetap di domain asal |
| Izin baru pada peran bawaan diberikan ke tenant yang sudah ada lewat migrasi tenant | `ensure_tenant` baru berjalan saat ada anggota yang pertama kali masuk, atau saat izin seseorang disimpan |
| `ats` memakai `approvals` dan `organization` lewat akarnya (`Subject::Requisition`; departemen hanya dibaca untuk validasi); `approvals` hanya tahu jenis permintaan dan izin `ats.manage`, tidak aturan rekrutmen | Persetujuan, delegasi, batas waktu, dan Kotak persetujuan tidak diduplikasi; satu arah: `ats` bergantung pada `approvals` |
| `ats` memakai `employees` lewat akarnya di `ats/infrastructure/employee_letters.rs` (port `Letters`: templat surat, penyedia tanda tangan) dan `fill` untuk mengisi isian; `Subject::Offer` mengikuti aturan persetujuan `requisition` (`Subject::ruled_by`); offer disimpan di `ats_offers`, bukan `signature_requests` | Satu pengelola templat dan satu penyedia tanda tangan; kandidat bukan karyawan; satu arah: `ats` bergantung pada `employees` |
| `ats` memberi tahu pewawancara dan pengirim offer lewat port `Team` miliknya (`infrastructure/bell_team.rs`: lonceng `shared/notifications` dan pemegang `ats.evaluate` dari `shared/auth/access.rs`); nama dan status pewawancara dibaca dari `organization` | Domain tidak mengenal tabel lonceng atau peran; use case bisa dijalankan dengan tiruan |

### Keputusan per mutation (§7)

| Mutation | Audit | Event outbox | Idempotency | Transaksi |
|---|---|---|---|---|
| Tambah karyawan | `employee.created` | `hrms.employee.created.v1` | Nomor karyawan unik | Ya |
| Ubah karyawan | `employee.updated` | `updated.v1` / `terminated.v1` | Tanpa perubahan, tanpa tulisan | Ya |
| Ubah profil sendiri | `profile.updated` | `updated.v1` | Tanpa perubahan, tanpa tulisan | Ya |
| Hapus karyawan | `employee.deleted` | `terminated.v1` bila belum berhenti | Data terhapus tidak ditemukan lagi | Ya |
| Import | `employee.imported`, satu per berkas | Satu per karyawan yang berubah | Nomor karyawan; unggah ulang tidak menulis | Ya |
| Export | `employee.exported`, beserta keperluan dan kolom | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Tautkan / lepas akun | `employee.account_linked` / `_unlinked` | Tidak: hak lihat, bukan perubahan data | Tanpa perubahan, tanpa tulisan | Ya |
| Undang login | `employee.access_invited` per yang terkirim | Tidak | Tidak ada key: mengundang ulang memang mengirim ulang | Baris akses + audit |
| Cabut akses | `employee.access_revocation_requested` | Tidak | Key `revoke:<uuid>` ikut job ke platform | Baris akses + audit |
| Ubah izin | `access.updated` | Tidak | Tanpa perubahan, tanpa tulisan; giliran per orang | Ya |
| Lihat identitas lengkap | `employee.identity_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Ubah identitas | `employee.identity_updated`, nama field saja | `updated.v1`, nama field saja | Tanpa perubahan, tanpa tulisan; giliran per NIK | Ya |
| Ajukan perubahan kerja | `employee.employment_recorded` | Tidak: belum berlaku | Lewat API: `Idempotency-Key`. Di halaman tidak ada key: kiriman ganda terlihat sebagai dua pengajuan | Ya |
| Setujui perubahan kerja | `employee.employment_approved`; juga `organization.line_approved` bila menyebut atasan, `employee.updated` bila langsung berlaku | `employee.movement.v1` (tanggal, prorata); `updated.v1` / `terminated.v1` saat diterapkan | Sekali per pengajuan; giliran per tenant; pengaju dan orang yang bersangkutan ditolak | Ya |
| Tolak perubahan kerja | `employee.employment_rejected` | Tidak | Sekali per pengajuan | Ya |
| Batalkan catatan | `employee.employment_change_cancelled`; juga `organization.line_withdrawn` bila atasan barunya ditarik | Bila sudah disetujui: `employee.movement.v1` dengan `cancelled: true`; `reporting_line_changed.v1` bila garis ditarik | Yang sudah diterapkan atau dibatalkan ditolak; yang membuat lingkaran atasan ditolak utuh; giliran per tenant | Ya |
| Terapkan perubahan jatuh tempo | `employee.updated` tanpa aktor, bila berubah | `updated.v1` / `terminated.v1` bila berubah | `applied_at`: sekali per perubahan yang disetujui | Ya, per perubahan; pencabutan akses dikirim setelahnya |
| Simpan / arsipkan departemen dan jabatan | `organization.department_saved`, `_archived`, `position_saved`, `_archived` | `hrms.organization.changed.v1` | Kode unik; giliran per tenant | Ya |
| Ajukan garis atasan | `organization.line_proposed` | Tidak: belum berlaku | Pengajuan yang sama sedang menunggu ditolak; lewat API juga `Idempotency-Key` | Ya |
| Setujui / tolak garis atasan | `organization.line_approved` / `_rejected` | `hrms.organization.reporting_line_changed.v1` bila disetujui | Sekali per pengajuan; giliran per tenant; siklus ditolak | Ya |
| Akhiri garis matrix | `organization.line_ended` | `reporting_line_changed.v1` | Yang sudah berakhir ditolak | Ya |
| Beri / cabut delegasi | `organization.delegated` / `organization.delegation_revoked` | Tidak | Yang sudah dicabut ditolak | Ya |
| Tandai / batalkan item offboarding | `employee.offboarding_ticked` / `_unticked` | Tidak | Tanpa perubahan, tanpa tulisan; unik per karyawan dan item | Ya |
| Kirim pengingat (termasuk ke atasan langsung untuk akhir kontrak) | Tidak: tidak mengubah data karyawan | Tidak | `reminders_sent` per jenis, subjek, tanggal, dan tahap; sedikitnya sekali | Tidak |
| Daftarkan aset | `employee.asset_registered` | Tidak | Kode dan nomor seri unik; giliran per tenant | Ya |
| Ubah aset inventaris | `employee.asset_updated` | Tidak | Giliran per tenant; status aset yang dipegang tidak berubah di sini | Ya |
| Serahkan aset | `employee.asset_handed_over` | Tidak | Hanya aset tersedia; kode atau nomor seri yang sedang dipegang ditolak | Ya |
| Terima aset kembali | `employee.asset_returned` | Tidak | Yang sudah kembali ditolak | Ya |
| Unggah dokumen | `employee.document_uploaded` | Tidak | Tidak ada key: unggah ulang menyimpan salinan kedua | Baris + audit; berkas ditulis lebih dulu |
| Unduh dokumen | `employee.document_downloaded` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Hapus dokumen | `employee.document_deleted` | Tidak | Yang sudah dihapus tidak ditemukan lagi | Ya |
| Simpan templat dokumen | `signature.template_saved` | Tidak | Nama unik per tenant | Ya |
| Hapus templat dokumen | `signature.template_removed` | Tidak | Yang sudah dihapus tidak ditemukan lagi; dokumen yang sudah dibuat tetap | Ya |
| Buat draf tanda tangan | `signature.requested` | Tidak | Tidak ada key: kiriman ganda terlihat sebagai dua draf | Ya |
| Buang draf | `signature.discarded` | Tidak | Hanya draf | Ya |
| Tandatangani & kirim | `signature.sent` | Tidak; lonceng karyawan | Hanya draf | Ya |
| Karyawan membuka dokumen | Tidak: dicatat di `signature_events` | Tidak | Satu kali per `event_id` | Ya |
| Karyawan menandatangani / menolak (halaman atau webhook) | `signature.signed` / `signature.declined` | Tidak; lonceng HR | `event_id` di `signature_events` sekali; dokumen yang sudah selesai tidak berubah | Ya, termasuk salinan PDF di dokumen karyawan |
| Ajukan export data identitas | `employee.identity_export_requested`, beserta keperluan | Tidak | Tidak ada key: pengajuan ganda terlihat sebagai dua baris | Baris pengajuan + audit |
| Setujui / tolak pengajuan | `employee.identity_export_approved` / `_rejected` | Tidak | Sekali per pengajuan; pengaju tidak bisa memutuskan sendiri | Ya |
| Unduh export data identitas | `employee.identity_exported`, beserta keperluan | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Catat riwayat impor | Tidak: catatan hasil, bukan perubahan data karyawan | Tidak | Satu baris per unggahan, termasuk yang ditolak | Tidak |
| Bandingkan daftar (rekonsiliasi) | `reconciliation.compared`, satu per berkas | Tidak | Unggah ulang memperbarui yang terbuka dan menutup yang sudah tidak ada; giliran per sumber | Ya |
| Tentukan penanggung jawab selisih | `reconciliation.issue_assigned` | Tidak | Hanya yang masih terbuka | Ya |
| Tandai selisih selesai | `reconciliation.issue_resolved` | Tidak | Yang sudah selesai ditolak | Ya |
| Lihat akses data rahasia | Tidak (membaca audit) | Tidak | Tidak perlu | Tidak perlu |
| Tandai notifikasi dibaca | Tidak: hanya milik sendiri | Tidak | Menandai ulang tidak mengubah apa pun | Tidak |
| Simpan / arsipkan lokasi absensi | `attendance.site_saved`, `_archived` | Tidak | Nama unik; giliran per tenant | Ya |
| Tugaskan / akhiri lokasi karyawan | `attendance.site_assigned`, `_unassigned` | Tidak | Giliran per tenant | Ya |
| Simpan / arsipkan shift | `attendance.shift_saved`, `_archived` | Tidak | Kode unik | Ya |
| Susun / salin / hapus roster | `attendance.roster_set`, `_removed` | Tidak | Tumpang tindih dan hari yang sudah diabsen ditolak utuh | Ya |
| Absen masuk / pulang | `attendance.clocked_in`, `_out` | `hrms.attendance.clocked_in.v1`, `clocked_out.v1`; juga `exception.v1` bila perlu ditinjau | `client_key` unik per karyawan; API juga `Idempotency-Key`; giliran per orang | Ya |
| Ajukan / tarik koreksi | `attendance.correction_requested`, `_withdrawn` | Tidak: belum berlaku | Satu koreksi menunggu per shift per tanggal; API juga `Idempotency-Key` | Ya |
| Setujui / tolak koreksi | `attendance.correction_approved`, `_rejected` | `hrms.attendance.correction_approved.v1` bila disetujui | Sekali per pengajuan; pengaju ditolak | Ya |
| Tinjau absen | `attendance.punch_approved`, `_rejected` | Tidak | Sekali per absen; pemiliknya ditolak | Ya |
| Impor log mesin (unggah berkas) | `attendance.log_imported`, ditambah `clocked_in`/`_out` per ketukan | Sama seperti absen: `clocked_in.v1`, `clocked_out.v1`, `exception.v1` bila menunggu | Ketukan mesin pada detik yang sama dicatat sekali; ketukan dalam 3 menit diabaikan; satu transaksi dan satu giliran per orang | Ya |
| Kiriman adapter mesin (bertanda tangan) | `attendance.clocked_in`, `_out`, tanpa aktor | Sama seperti impor | Sama seperti impor | Ya |
| Lepas tinjauan ketukan mesin yang sudah berpasangan | `attendance.punch_released` | Tidak | Hanya ketukan mesin yang masih menunggu; loncengnya diselesaikan | Ya |
| Daftarkan / ubah / cabut mesin, minta log ulang | `attendance.machine_added`, `_changed`, `_archived`, `_resend_asked` | Tidak | Nomor seri unik di seluruh platform (basis data pusat `attendance_devices`); tenant ditulis dulu, pusat di transaksi yang sama | Ya |
| Kiriman mesin ADMS (`/iclock`) | `attendance.clocked_in`, `_out`, tanpa aktor | Sama seperti impor | Sama seperti impor; mesin mengulang sampai dijawab `OK` | Ya |
| Simpan / hapus profil pemetaan log mesin | `attendance.log_profile_saved`, `_removed` | Tidak | Nama unik per tenant; nama sama menimpa | Ya |
| Lihat selfie / bukti koreksi | `attendance.selfie_viewed`, `evidence_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Unduh rekap absensi | `attendance.recap_exported` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Ingatkan belum absen | Tidak: tidak mengubah data | Tidak | `alerted_at` per jadwal; lonceng per kunci | Ya |
| Hapus selfie lewat 90 hari | `attendance.selfies_purged`, tanpa aktor | Tidak | Selfie yang sudah dihapus tidak dicari lagi | Tidak: berkas dihapus lebih dulu, yang gagal diulang besok |
| Simpan aturan persetujuan | `approvals.rule_saved` | Tidak | Tiap simpan menaikkan versi; pengajuan yang berjalan tetap pada syaratnya | Ya |
| Ingatkan yang menunggu (`approvals:remind` harian, `approvals:deadlines` tiap jam) | Tidak: tidak mengubah data pengajuan | Tidak | Lonceng per kunci giliran; `reminded_at` sekali per giliran | Tidak perlu |
| Lewat batas waktu (`leave:lapse-approvals`, `overtime:lapse-approvals`) | Setuju otomatis: `approvals.step_approved` / `approved` tanpa aktor, `lapsed: true`. Eskalasi ke HR: tidak | Tidak | `overdue_at` sekali per giliran; giliran yang sudah dijawab ditolak | Ya |
| Tutup pengajuan orang berhenti atau disuspend (`leave:`, `overtime:`, `attendance:`, `profile:close-departed` tiap jam, tanpa aktor) | `leave.cancelled` / `overtime.cancelled` / `attendance.swap_cancelled` / `profile.change_cancelled`, dan `approvals.cancelled` | Tidak | Hanya yang masih menunggu | Ya |
| Simpan batas waktu antrean lain | `approvals.limit_saved` | Tidak | Menulis nilai yang sama | Ya |
| Ingatkan antrean lain (`attendance:`, `employees:`, `organization:chase` tiap jam) | Tidak: tidak mengubah data pengajuan | Tidak | Lonceng per kunci pengingat | Tidak perlu |
| Simpan templat notifikasi | `notifications.template_saved` | Tidak | Menulis nilai yang sama | Ya |
| Ajukan cuti | `leave.requested`, `approvals.submitted`; lonceng penyetuju | Tidak | Tanggal yang tumpang tindih ditolak; giliran per orang | Ya |
| Ajukan lembur | `overtime.requested`, `approvals.submitted`; lonceng penyetuju | Tidak | Jam yang tumpang tindih ditolak; giliran per orang | Ya |
| Putuskan cuti / lembur | `approvals.step_approved` / `approved` / `rejected`, dan `leave.*` / `overtime.*` saat selesai | Tidak | Tiap tingkat dijawab sekali; giliran per orang | Ya |
| Batalkan cuti / lembur | `leave.cancelled` / `overtime.cancelled`, `approvals.cancelled` bila masih menunggu | Tidak | Yang sudah dibatalkan ditolak | Ya |
| Simpan / arsipkan jenis cuti | `leave.type_saved`, `_archived` | Tidak | Nama unik | Ya |
| Beri atau kurangi jatah cuti | `leave.granted` | Tidak | Tidak ada key: kiriman ganda menambah dua baris buku besar, dikoreksi dengan angka negatif | Ya |
| Lihat lampiran cuti | `leave.attachment_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Tambah / hapus hari libur, pola hari kerja | `attendance.holiday_added`, `_removed`, `work_week_saved` | Tidak | Satu libur per tanggal | Ya |
| Simpan aturan lembur | `overtime.rules_saved` | Tidak | Menulis nilai yang sama | Ya |
| Simpan / arsipkan kategori reimbursement | `reimbursement.category_saved`, `_archived` | Tidak | Nama unik tanpa membedakan huruf besar kecil; yang diarsipkan tidak ditemukan lagi | Ya |
| Ajukan klaim reimbursement | `reimbursement.requested`, `approvals.submitted`; lonceng penyetuju | Tidak | Struk (sidik SHA-256) atau klaim yang sama dengan klaim aktif ditolak; plafon dihitung dalam satu giliran per karyawan, dengan jumlah yang disetujui bagi klaim yang sudah dijawab dan jumlah ajuan bagi yang menunggu; permintaan persetujuan membawa `adjustable_amount` (jumlah ajuan) sebagai batas atas jawaban | Ya; berkas ditulis lebih dulu dan dibuang bila ditolak |
| Putuskan klaim | `approvals.step_approved` / `approved` / `rejected`, dan `reimbursement.approved` / `rejected` saat selesai (memuat `requested_amount` dan `approved_amount`); `reimbursement.amount_adjusted` (jumlah ajuan, sebelum, sesudah) tiap kali satu giliran mengubah jumlah yang disetujui | Tidak: peristiwa bayar membawa kedua jumlah | Tiap tingkat dijawab sekali; giliran per orang. Penyetuju boleh menyetujui lebih kecil dari ajuan (lebih dari nol, tidak melebihi ajuan) dengan alasan wajib, yang ikut ke catatan giliran dan ke karyawan; tanpa jumlah, klaim dipertahankan seperti sekarang (giliran berikutnya tidak menaikkannya diam-diam); menaikkan kembali dicek ulang terhadap plafon bulan dan tahun tanpa menghitung dua kali klaim itu sendiri; yang ditolak tidak menyimpan jumlah | Ya |
| Batalkan klaim | `reimbursement.cancelled`, `approvals.cancelled` | Tidak | Hanya yang menunggu dan hanya oleh pemiliknya | Ya |
| Tandai klaim dibayar langsung | `reimbursement.paid` | `hrms.reimbursement.paid.v1`: `amount` adalah yang dibayar (`approved_amount`), ditambah `requested_amount` dan `approved_amount`; tambahan field saja, tidak ada konsumen yang rusak, jadi tetap `v1` | Hanya klaim disetujui yang belum ikut periode payroll | Ya |
| Lihat struk klaim | `reimbursement.receipt_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Simpan aturan kasbon | `cash_advance.policy_saved` (termasuk `interest_bps_per_year` dan `max_interest_bps`) | Tidak | Menulis nilai yang sama; satu baris per tenant. Bunga tahunan (basis poin, bawaan 0) tidak boleh melebihi batas bunga, dan batas bunga paling tinggi 10.000 (100%); bawaan batas 2.400 (24%) | Ya |
| Ajukan kasbon | `cash_advance.requested`, `approvals.submitted`; lonceng penyetuju | Tidak | Jumlah ≤ batas kali gaji pokok + tunjangan tetap, tenor ≤ batas, satu kasbon terbuka (batas dapat diatur); dihitung dalam satu giliran per karyawan | Ya |
| Putuskan kasbon | `approvals.step_approved` / `approved` / `rejected`, dan `cash_advance.approved` / `rejected` saat selesai | Tidak | Tiap tingkat dijawab sekali; giliran per orang | Ya |
| Batalkan kasbon | `cash_advance.cancelled`, `approvals.cancelled` | Tidak | Hanya yang menunggu dan hanya oleh pemiliknya | Ya |
| Cairkan kasbon | `cash_advance.disbursed` (dengan `interest_bps` dan `interest_total`); jadwal cicilan dibuat | `hrms.cash_advance.disbursed.v1`: ditambah `interest_bps`, `interest_total`, dan `total` (tambahan field, tetap `v1`) | Hanya kasbon disetujui yang belum cair; bunga flat (pokok x bunga tahunan x tenor / 12, dibulatkan ke rupiah) dikunci saat ini dan tidak ikut berubah bila aturan diubah kemudian; cicilan mulai bulan setelah tanggal cair, cicilan = bagian pokok + bagian bunga, sisa pembagian pokok dan bunga di cicilan terakhir | Ya |
| Lunasi kasbon lebih awal | `cash_advance.settled_early` (`remaining`, `principal`, `interest_due`, `interest_waived`) | `hrms.cash_advance.settled.v1`: `remaining` adalah yang dibayar, ditambah `principal`, `interest_due`, `interest_waived` (tetap `v1`) | Ditolak bila ada cicilan yang sedang dibawa periode payroll; yang dibayar sisa pokok ditambah bunga cicilan yang sudah jatuh tempo (bulan payroll berjalan atau sebelumnya), bunga cicilan mendatang dibebaskan dan dicatat pada tiap cicilan dan di audit | Ya |
| Geser atau bebaskan cicilan gagal | `cash_advance.installment_postponed` / `_waived` | Tidak | Hanya cicilan berstatus gagal; membebaskan wajib beralasan; cicilan yang digeser membawa bagian pokok dan bunga yang sama | Ya |
| Catat gaji | `payroll.salary_recorded`, tanpa angka | Tidak | Tidak ada key: kiriman ganda menambah baris yang sama, yang terakhir berlaku | Ya |
| Simpan cut-off | `payroll.settings_saved` | Tidak | Menulis nilai yang sama | Ya |
| Unduh simulasi payroll | `payroll.exported` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Susun pratinjau periode payroll | `payroll.cutoff_prepared` | Tidak | Satu periode satu kunci penasihat (`pg_advisory_xact_lock`); menyusun ulang menggantikan draf; periode terkunci ditolak | Ya |
| Kunci periode payroll | `payroll.cutoff_locked` | `hrms.payroll.cutoff_locked.v1` | Orang kedua (bukan penyusun) dengan `payroll.lock`; tidak ada penghalang kesiapan; klaim dan cicilan masih layak dibayar, bila tidak `Stale`; draf menjadi final | Ya; gagal sebagian dibatalkan semuanya |
| Serahkan periode ke Finance | `payroll.cutoff_exported` | `hrms.payroll.cutoff_exported.v1` | Kunci idempotensi `<tenant>:<periode>:v<versi>`: serah ulang versi yang sama mengembalikan yang sudah ada; sidik SHA-256 berkas | Ya |
| Unduh berkas serah (CSV/JSON) | `payroll.exported` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Akui periode oleh Finance | `payroll.cutoff_acknowledged`; selisih total: `payroll.export_mismatched` | `hrms.payroll.cutoff_acknowledged.v1`, `hrms.payroll.deduction_reconciled.v1` | Referensi wajib; total harus sama, bila beda dicatat satu pengecualian terbuka dan ditolak; referensi sama diulang tidak berubah, referensi lain ditolak | Ya |
| Selesaikan pengecualian | `payroll.exception_resolved` | Tidak | Geser atau bebaskan cicilan gagal, tutup selisih; membebaskan dan menutup wajib catatan; hanya yang masih terbuka | Ya |
| Buka kembali periode payroll | `payroll.cutoff_reopened`; `reimbursement.payment_reversed`, `cash_advance.deduction_reversed` bila sudah diakui | `hrms.payroll.cutoff_reopened.v1` | `payroll.reopen` dan alasan wajib; snapshot final menjadi digantikan, versi bertambah, kembali ke pratinjau | Ya |
| Simpan titik akuntansi | `integrations.endpoint_saved` (host saja, `active`, `secret_changed`; tidak ada path, tidak ada rahasia) | Tidak | Satu titik per tenant (`tenant_id` unik); rahasia kosong mempertahankan yang tersimpan, rahasia pertama wajib 24 karakter atau lebih; alamat harus https (http hanya untuk localhost di luar produksi, diurai dengan `url`, bukan awalan teks); di produksi alamat jaringan internal ditolak | Ya |
| Uji titik akuntansi | `integrations.endpoint_tested` (diterima atau tidak, kode) | Tidak | Satu panggilan bertanda tangan tanpa percobaan ulang; hasil terakhir disimpan di titik | Ya (hasil), panggilan di luar transaksi |
| Buat pengiriman saat periode diserahkan | Tidak (tercakup `payroll.cutoff_exported`) | Tidak | Satu baris per kunci idempotensi `(tenant_id, idempotency_key)`; hanya bila ada titik aktif; dibuat dalam transaksi serah, jadi serah tidak pernah menunggu penerima; periode yang diserahkan sebelum titik ada tidak dikirim otomatis | Ya, bersama serah |
| Kirim pengiriman jatuh tempo (`integrations:deliver`, tiap menit) | `integrations.delivery_failed` pada kegagalan terakhir | Tidak | Tiap percobaan diklaim dengan compare-and-set pada `attempts` dan masa sewa 5 menit, jadi dua proses tidak mengirim percobaan yang sama; selang 1, 5, 30, 120, 720 menit, paling banyak 6 percobaan; tanpa redirect, batas waktu 10 detik, header `Idempotency-Key` sama di semua percobaan; 2xx berarti diterima penerima, bukan diakui | Ya per hasil; panggilan di luar transaksi |
| Pengiriman gagal (percobaan ke-6) menjadi pengecualian | `payroll.delivery_failed` | Tidak | Satu pengecualian `delivery_failed` terbuka per periode; hanya bila versi periode masih versi yang dikirim; diterima belakangan menutupnya | Ya |
| Kirim ulang pengiriman gagal | `integrations.delivery_resent` | Tidak | Hanya status gagal (selain itu ditolak); isi dan kunci tidak berubah; percobaan dihitung dari awal | Ya |
| Pengakuan lewat API (`POST /api/v1/hrms/payroll/exports/{key}/acknowledgement`) | `payroll.cutoff_acknowledged`; selisih total: `payroll.export_mismatched` | `hrms.payroll.cutoff_acknowledged.v1`, `hrms.payroll.deduction_reconciled.v1` | Use case yang sama dengan halaman; `payroll.manage`; kunci yang tidak ada di tenant pemanggil `404` siapa pun pemiliknya; versi tergantikan `409 export_superseded`; total beda `409 export_mismatch` dan periode tetap diserahkan; referensi sama diulang `replayed: true` tanpa tulisan | Ya |
| Buka kembali periode: batalkan pengiriman | `payroll.cutoff_reopened` memuat `delivery_called_off` | Tidak | Pengiriman versi lama yang belum diterima dibatalkan; pengecualian `delivery_failed` ditutup | Ya, bersama pembukaan |
| Unduh selisih akuntansi (CSV) | Tidak (hanya baca) | Tidak | Sel teks yang berawal `=`, `+`, `-`, atau `@` diberi awalan `'`; angka tetap angka | Tidak perlu |
| Buka rincian gaji sendiri | `payroll.payslip_viewed`, satu baris `payroll_slip_views` | Tidak | Hanya periode yang sudah diserahkan dan hanya milik sendiri (yang lain 404) | Tidak perlu |
| Tambah tarif atau tabel tarif | `statutory.rates_added` (jenis, kode, tanggal berlaku, jumlah baris; tanpa angka) | Tidak | Perlu `statutory.manage`; sumber wajib; tarif yang sama (jenis, kode, tanggal) ditolak; tabel harus urut, baris terakhir tanpa batas; tarif tidak pernah ditimpa, periode terkunci tidak berubah | Ya |
| Muat tarif bawaan | `statutory.defaults_loaded` | Tidak | Hanya bila belum ada tarif; tiap baris membawa sumbernya | Ya |
| Simpan pengaturan perhitungan | `statutory.settings_saved` (menyala atau tidak, kelas risiko) | Tidak | Kelas risiko 1 sampai 5; menulis nilai yang sama; hanya memengaruhi pratinjau yang disusun sesudahnya | Ya |
| Simpan data pajak karyawan | `statutory.employee_saved` (jenis perubahan, tanpa status dan alasan); status PTKP juga menjadi perubahan identitas di audit `employees` | Tidak | Status hanya salah satu dari delapan (K/I dan HB ditolak dengan alasan PP 58/2023 Pasal 2 ayat 4); audit juga memuat `gross_up`, `foreign_national`, `residency`, `domestic_from`, `domestic_until`; gross-up hanya bersama `tax_borne`; tanggal berakhir tidak sebelum tanggal mulai dan sama tahun; iuran yang tidak dikenakan wajib beralasan, satu per jenis; menyimpan ulang mengganti isi sebelumnya | Ya |
| Tambah atau hapus hari raya THR | `statutory.thr_added`, `statutory.thr_removed` | Tidak | Periode berbentuk `YYYY-MM`; hari raya menghasilkan baris `Thr` di pratinjau periodenya | Ya |
| Susun pratinjau dengan perhitungan menyala | `payroll.cutoff_prepared` (versi aturan `hrms.payroll.rules.v2`) | Kontrak ekspor `hrms.payroll.cutoff.v2` | Baris `Bpjs`, `Pph21`, `Thr`, `EmployerContribution`, `TaxBorne`; baris tarif yang dipakai disimpan di `basis`; bersih negatif, status PTKP kosong, atau tarif tidak ada menjadi penghalang kunci. Hanya bila ada baris `tax_allowance` (gross-up), `pph21_surcharge` (tambahan 20% tanpa NPWP/NIK), `pph26`, atau `loan_benefit` (manfaat pinjaman bunga rendah), versi aturan `hrms.payroll.rules.v4` dan kontrak `hrms.payroll.cutoff.v4` (v3 ditambah empat komponen itu); periode yang tidak memuatnya tetap v2 atau v3 | Ya |
| Simpan aturan penarikan upah | `earned_wage.policy_saved` (penyedia, host alamat, batas, biaya, versi syarat, pernyataan dan versinya; tanpa rahasia dan tanpa jalur alamat) | Tidak | `earned_wage.manage` company-wide; mati bawaan, menyalakan butuh pernyataan; batas 1-100%, minimum tidak melebihi maksimum, biaya tetap paling banyak Rp 1.000.000 atau persen paling banyak 1000 basis poin; alamat https (http hanya loopback di luar produksi), jaringan internal ditolak di produksi; rahasia pertama wajib 24 karakter atau lebih, rahasia kosong mempertahankan yang tersimpan; versi syarat naik bila batas persen, minimum, maksimum, jumlah per periode, masa kerja minimal, biaya, atau teks syarat berubah (penyimpanan pertama sebelum pernah dinyalakan tidak menaikkan) | Ya |
| Setujui syarat penarikan | `earned_wage.consent_given` (versi syarat) | Tidak | Satu persetujuan per (karyawan, versi); versi yang bukan versi sekarang ditolak; menyetujui ulang tidak menambah baris | Ya |
| Tarik upah | `earned_wage.requested`, lalu `earned_wage.paid`, `.failed`, atau `.unknown` | `hrms.earned_wage.paid.v1` saat dibayarkan | Kunci formulir `(tenant_id, client_key)` unik: kiriman ganda mengembalikan penarikan yang sama; kunci per karyawan `pg_advisory_xact_lock` menyerialkan permintaan; persetujuan versi sekarang, batas (`limit`) dan jumlah per periode diperiksa di dalam kunci; yang melebihi batas ditolak sebelum dikirim; referensi penarikan menjadi `Idempotency-Key` ke penyedia; baris `requested` dibuat dan diklaim (compare-and-set pada `attempts`) di transaksi sendiri, panggilan ke penyedia di luar transaksi | Ya per langkah; panggilan di luar transaksi. Lewat rute bearer `POST /api/v1/hrms/earned-wage/withdrawals`, kunci klien diturunkan dari `Idempotency-Key` (wajib); lonceng lewat port `Bell` (`earned_wage/infrastructure/bell_notices.rs` memakai `shared::notifications`), hanya saat status benar-benar berpindah, satu per penarikan dan keadaan |
| Tanya status penarikan (`earned_wage:reconcile` tiap lima menit, atau tombol) | `earned_wage.status_checked`, bila berubah `earned_wage.paid` atau `.failed` | `hrms.earned_wage.paid.v1` bila dibayarkan | `unknown` ditanyakan ke penyedia sebelum apa pun dikirim lagi; penyedia menjawab "tidak ada" (404) maka referensi yang sama dikirim ulang paling banyak 3 kali; penarikan yang tidak pernah terkirim dikirim sekali; satu tenant yang gagal tidak menghentikan yang lain | Ya per hasil; panggilan di luar transaksi |
| Catat hasil atau tutup penarikan | `earned_wage.confirmed` (dibayarkan atau tidak, catatan), `earned_wage.closed` | Tidak | `earned_wage.manage`; catatan wajib; hanya `unknown` bisa dicatat hasilnya dan hanya `failed` bisa ditutup; yang sudah ditutup tidak berubah | Ya |
| Potong penarikan di payroll (kunci periode) | Tidak ada baris audit EWA sendiri: `payroll.cutoff_locked` mencatat kuncinya; snapshot memuat baris `ewa` negatif; potongan yang kurang membuat pengecualian periode `ewa_deduction_failed` | Tidak | Dari `room` K1 yang sama dengan kasbon, sesudah BPJS dan PPh 21; ikatan ke snapshot dengan compare-and-set dan hitungan baris (409 bila `Stale`); penarikan `unknown` tidak diikat dan menjadi peringatan kesiapan; kontrak ekspor `hrms.payroll.cutoff.v3` hanya bila ada baris `ewa` | Ya, bersama kunci |
| Akui periode: potongan penarikan | `earned_wage.repaid` | `hrms.earned_wage.repaid.v1` | Hanya yang terikat di snapshot yang diakui; diulang tidak berubah | Ya, bersama pengakuan |
| Buka kembali periode: lepas penarikan | `earned_wage.repayment_reversed` bila sudah diakui; ikatan dilepas; pengecualian `ewa_deduction_failed` terbuka ditutup | Tidak | Snapshot lama tidak berubah; yang digeser atau dibebaskan tetap | Ya, bersama pembukaan |
| Geser atau bebaskan potongan penarikan yang gagal | `earned_wage.repayment_postponed` / `_waived` | Tidak | Hanya pengecualian `ewa_deduction_failed` terbuka; geser ke periode berikutnya, jumlah tetap; membebaskan wajib catatan | Ya |
| Unduh eksposur penarikan (CSV) | `earned_wage.exposure_exported` (jumlah baris) | Tidak | `earned_wage.manage` company-wide; sel teks lewat `safe_cell`; hasilnya kalimat tetap tanpa alamat atau isi balasan penyedia | Tidak perlu |
| Simpan pembaca struk | `integrations.reader_saved` (penyedia, host, menyala atau tidak, pernyataan dan versinya, `secret_changed`; tanpa rahasia dan tanpa jalur) | Tidak | `integrations.manage` company-wide; mati bawaan, menyalakan butuh pernyataan (`hrms.receipt.reader.declaration.v1`); alamat https (http hanya loopback di luar produksi), jaringan internal ditolak di produksi; rahasia pertama 24 karakter atau lebih | Ya |
| Baca struk untuk formulir klaim | `integrations.receipt_sent` (penyedia, host, SHA-256, byte; tanpa isi) ditulis **sebelum** dikirim; `reimbursement.receipt_read` (penyedia dan apakah ada total, tanpa isi) saat hasil disimpan | Tidak | Hanya bila pembaca menyala; batas berkas 5 MB, pdf, jpg, png; hasil disimpan per (tenant, karyawan, SHA-256) dan menggantikan hasil sebelumnya; pembaca yang gagal atau mati tidak menulis apa pun selain catatan kirim dan tidak menghalangi klaim; panggilan di luar transaksi | Ya (hasil) |
| Ajukan klaim dengan hasil baca | `reimbursement.requested` seperti biasa; hasil baca ditautkan ke klaim berdasar SHA-256 berkas yang diunggah | Tidak | Hasil dicari untuk (karyawan, berkas) dan tidak pernah dari isian formulir; cek "Total struk dan klaim" berstatus peringatan bila selisih lebih dari 1% dari jumlah klaim | Ya, bersama klaim |
| Unduh data bukti potong tahunan (CSV) | `payroll.withholding_exported` (tahun, jumlah baris) | Tidak | Perlu `statutory.manage` company-wide; hanya karyawan yang periode terakhirnya terkunci; sel teks lewat `safe_cell`; ditandai bukan dokumen DJP | Tidak perlu |
| Unduh data untuk templat BPA1 (CSV, `/payroll/withholding/bpa1`) | `payroll.withholding_exported` (tahun, jumlah baris), sama dengan berkas angka setahun | Tidak | Izin dan syarat sama; kolom berurutan seperti lembar DATA templat DJP 7 November 2024, ditambah empat kolom pembantu yang bukan milik templat; yang tidak diketahui HRMS dikosongkan dan disebut di kolom terakhir; rincian penghasilan dijumlahkan dari baris snapshot dan dibandingkan dengan bruto yang dipakai menghitung pajak; yang kena PPh Pasal 26 tidak ada; sel lewat `safe_cell`; ditandai bukan dokumen DJP | Tidak perlu |
| Kirim periode yang belum pernah dikirim ke sistem akuntansi (`POST /payroll/reconciliation/deliveries`) | `payroll.deliveries_queued` (daftar periode) bila ada yang masuk antrean | `hrms.payroll.cutoff_exported.v1` dengan isi dan kunci yang sama dengan serah asli | `payroll.manage`; tidak pernah otomatis saat titik akuntansi disimpan; hanya periode berstatus diserahkan (belum diakui) versi sekarang yang tidak punya pengiriman; titik akuntansi tidak ada atau mati menolak dengan alasannya dan tidak mengirim; kunci idempoten yang sama membuat pengiriman paling banyak satu walau tombol ditekan berulang atau serentak (periode dikunci per periode di transaksi) | Ya |
| Ajukan / batalkan perubahan data pribadi | `profile.change_requested`, `_cancelled` | Tidak: belum berlaku | Satu pengajuan menunggu per orang; API juga `Idempotency-Key`; giliran per tenant | Ya |
| Setujui / tolak perubahan data pribadi | `profile.change_approved` / `_rejected`; bila disetujui juga audit perubahan karyawan atau identitas | `updated.v1` bila disetujui | Sekali per pengajuan; pemohon sendiri ditolak | Ya |
| Buka pengajuan perubahan data atau buktinya | `employee.identity_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Ubah zona waktu tenant | `organization.time_zone_changed` (lama, baru, jumlah periode terkunci) | `hrms.organization.time_zone_changed.v1` | Giliran per tenant; zona yang sama tidak menulis; bila ada periode payroll terkunci atau diserahkan yang belum diakui, butuh pernyataan `knows`; data lama tidak berubah | Ya |
| Simpan / tarik pengumuman | `organization.announcement_saved`, `_withdrawn` | Tidak | Giliran per tenant; menarik ulang tidak menulis | Ya |
| Terbitkan pengumuman (halaman atau `announcements:publish-due` tiap menit, tanpa aktor) | `organization.announcement_published` | `hrms.organization.announcement_published.v1` | Hanya draf yang jatuh tempo; lonceng per kunci pengumuman; giliran per tenant | Ya |
| Baca pengumuman, pilih polling | Tidak: hanya jawaban sendiri | Tidak | Satu baca per versi; satu suara per orang, pilihan baru menggantikan | Satu tulisan |
| Unduh lampiran pengumuman | Tidak (hanya baca) | Tidak | Tidak perlu | Tidak perlu |
| Simpan pengaturan email perusahaan | `notifications.settings_changed` | Tidak | Menulis nilai yang sama | Ya |
| Nyalakan / matikan email sendiri | Tidak: hanya milik sendiri | Tidak | Menulis nilai yang sama; API juga `Idempotency-Key` | Satu tulisan |
| Kirim email notifikasi (`notifications:email` tiap menit) | Tidak: status di `notification_deliveries` | Tidak | Unik per notifikasi dan saluran; kunci per tenant; sedikitnya sekali | Tidak: kirim lalu catat |
| Kirim ulang email gagal | Tidak: hanya mengantrekan lagi | Tidak | Hanya yang berstatus gagal | Satu tulisan |
| Buat draf permintaan tenaga kerja | `ats.requisition_created` | `hrms.ats.requisition_created.v1` | Kunci formulir unik per (tenant, pengaju): kiriman ganda mengembalikan draf yang sama; nomor `REQ-<tahun>-<urut>` diberikan di bawah kunci penasihat per tenant dan tahun | Ya |
| Ubah draf permintaan | `ats.requisition_updated` (nama field saja) | Tidak: belum diajukan | Tanpa perubahan, tanpa tulisan; hanya draf milik sendiri | Ya |
| Ajukan permintaan tenaga kerja | `ats.requisition_submitted`, `approvals.submitted`; lonceng penyetuju | `hrms.ats.requisition_submitted.v1` | Yang sudah menunggu tidak ditulis ulang; satu permintaan persetujuan per permintaan (unik) | Ya |
| Putuskan permintaan tenaga kerja | `approvals.step_approved` / `approved` / `rejected`, dan `ats.requisition_approved` / `rejected` saat selesai | `hrms.ats.requisition_approved.v1` / `rejected.v1` | Tiap tingkat dijawab sekali; pengaju tidak memutuskan miliknya | Ya |
| Buka, tahan, lanjutkan, tutup permintaan | `ats.requisition_opened` / `_held` / `_resumed` / `_closed` (alasan) | `hrms.ats.requisition_opened.v1` dan seterusnya | Yang sudah berstatus itu tidak ditulis ulang; perpindahan lain yang tidak sah ditolak | Ya |
| Batalkan permintaan | `ats.requisition_cancelled`, `approvals.cancelled` bila menunggu | `hrms.ats.requisition_cancelled.v1` | Hanya pengaju, hanya draf atau menunggu; yang sudah dibatalkan tidak ditulis ulang | Ya |
| Kurangi jumlah yang disetujui | `ats.requisition_headcount_changed` (sebelum, sesudah) | `hrms.ats.requisition_headcount_changed.v1`; `filled.v1` bila jadi terpenuhi | Jumlah sama tidak ditulis; tidak boleh di bawah yang sudah dipekerjakan atau di atas yang disetujui | Ya |
| Catat satu penerimaan (dipakai konversi, Fase A4) | `ats.requisition_hire_recorded`; `ats.requisition_filled` bila penuh | `hrms.ats.requisition_filled.v1` bila penuh | Ditolak bila sudah penuh; giliran per permintaan | Ya |
| Tambah kandidat beserta persetujuannya | `ats.candidate_created` (id persetujuan) | `hrms.ats.candidate_created.v1` (hanya id) | Kunci formulir unik per (tenant, pengirim); giliran kandidat per tenant sehingga cek duplikat tidak berpacu | Ya |
| Ubah data kandidat | `ats.candidate_updated` (nama field saja) | `hrms.ats.candidate_updated.v1` | Tanpa perubahan, tanpa tulisan; duplikat baru ditolak kecuali ditegaskan | Ya |
| Unggah atau ganti CV | `ats.candidate_cv_uploaded` | `hrms.ats.candidate_cv_uploaded.v1` | Isi yang sama (sha256) tidak ditulis ulang; berkas lama dihapus setelah transaksi | Ya |
| Catat persetujuan baru | `ats.candidate_consent_recorded` (id persetujuan) | `hrms.ats.candidate_consent_recorded.v1` | Cara, tanggal, versi teks, dan bukti yang sama tidak ditulis ulang | Ya |
| Talent pool | `ats.candidate_talent_pool_changed` | `hrms.ats.candidate_talent_pool_changed.v1` | Nilai yang sama tidak ditulis | Ya |
| Gabungkan dua catatan kandidat | `ats.candidates_merged` (id yang dilebur) | `hrms.ats.candidates_merged.v1` | Yang sudah dilebur ke sana tidak ditulis ulang; hanya pasangan yang tampak orang sama. Lamaran, riwayat, wawancara, dan skor ikut pindah dalam transaksi yang sama (`combined_requisition_ids` di meta bila disatukan) | Ya |
| Impor kandidat | Satu `ats.candidates_imported` (hitungan dan id) | `hrms.ats.candidate_created.v1` per kandidat | Duplikat dilewati, jadi mengimpor ulang tidak menambah; satu galat membatalkan semua | Ya |
| Buka rincian kandidat, unduh CV atau bukti | `ats.candidate_viewed`, `ats.candidate_cv_downloaded`, `ats.candidate_consent_evidence_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Masukkan kandidat ke lowongan (juga lamar lagi) | `ats.application_added` (kandidat, permintaan, tahap) | `hrms.ats.application_added.v1` (hanya id) | Satu lamaran per (tenant, kandidat, permintaan); yang masih berjalan tidak ditulis ulang; giliran kandidat per tenant lalu permintaan | Ya |
| Pindahkan lamaran antar tahap | `ats.application_moved` (dari, ke, status; alasan hanya di riwayat terenkripsi) | `hrms.ats.application_moved.v1` | Versi lamaran: kartu yang sudah dipindahkan orang lain ditolak; tujuan yang sama dari orang yang sama tidak ditulis ulang | Ya |
| Catat kandidat mundur | `ats.application_withdrawn` | `hrms.ats.application_withdrawn.v1` | Yang sudah mundur tidak ditulis ulang; versi lamaran | Ya |
| Tambah, ganti nama, urutkan, hapus tahap | `ats.stage_added` / `_renamed` / `_reordered` / `_removed` | `hrms.ats.stages_changed.v1` | Nama unik per permintaan; nilai yang sama tidak ditulis; yang berisi kandidat ditolak | Ya |
| Jadwalkan wawancara | `ats.interview_scheduled` (id pewawancara); lonceng pewawancara | `hrms.ats.interview_scheduled.v1` | Kunci formulir unik per (tenant, pengirim) | Ya |
| Batalkan wawancara | `ats.interview_cancelled`; lonceng pewawancara | `hrms.ats.interview_cancelled.v1` | Yang sudah dibatalkan tidak ditulis ulang; yang sudah punya scorecard ditolak | Ya |
| Serahkan scorecard | `ats.scorecard_submitted` (id saja, tanpa skor) | `hrms.ats.scorecard_submitted.v1` | Satu per (tenant, wawancara, pewawancara); kiriman sama tidak ditulis ulang; isi berbeda ditolak | Ya |
| Buat offer (juga versi baru) | `ats.offer_created` (id offer, lamaran, permintaan, versi, status) | `hrms.ats.offer_created.v1` (sama, tanpa nama dan gaji) | Kunci formulir unik per (tenant, pembuat); paling banyak satu offer berlaku per lamaran (indeks unik parsial) | Ya |
| Ubah draf offer yang belum pernah diajukan | `ats.offer_updated` | `hrms.ats.offer_updated.v1` | Isi yang sama tidak ditulis; selain draf seperti itu, mengubah berarti tarik lalu versi baru dalam satu transaksi | Ya |
| Ajukan persetujuan offer di atas anggaran | `ats.offer_submitted`, `approvals.submitted`; lonceng penyetuju | `hrms.ats.offer_submitted.v1` | Yang sudah menunggu tidak ditulis ulang; satu permintaan persetujuan per versi | Ya |
| Putuskan offer | `approvals.step_approved` / `approved` / `rejected`, dan `ats.offer_approved` / `rejected` saat selesai | `hrms.ats.offer_approved.v1` / `rejected.v1` | Tiap tingkat dijawab sekali; pengaju tidak memutuskan miliknya | Ya |
| Kirim offer | `ats.offer_sent` | `hrms.ats.offer_sent.v1` | Yang sudah terkirim tidak ditulis ulang; penyedia dipanggil sekali di bawah kunci kandidat dan permintaan | Ya |
| Catat jawaban offer | `ats.offer_accepted` / `_declined` / `_no_response` (alasan hanya terenkripsi di baris offer) | `hrms.ats.offer_accepted.v1` dan seterusnya | Jawaban yang sama tidak ditulis ulang; jawaban lain ditolak | Ya |
| Tarik offer (juga karena lamaran berakhir atau digabung) | `ats.offer_withdrawn`, `approvals.cancelled` bila menunggu | `hrms.ats.offer_withdrawn.v1` | Yang sudah ditarik tidak ditulis ulang | Ya |
| Offer kedaluwarsa (`ats:offers-due`) | `ats.offer_expired` tanpa aktor | `hrms.ats.offer_expired.v1` | Hanya yang masih `sent`; diperiksa ulang di bawah kunci | Ya |
| Ingatkan offer yang hampir berakhir (`ats:offers-due`) | Tidak: offer tidak berubah, hanya tanda sudah diingatkan | Tidak | `reminded_on` diisi sekali per versi; lonceng dengan kunci per offer | Ya |
| Unduh surat penawaran | `ats.offer_downloaded` dengan subjek `ats_candidate:{id}` (masuk Akses data rahasia) | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Unduh undangan `.ics`, buka papan pipeline, lamaran, Wawancara saya, talent pool | Tidak: tidak memuat kontak kandidat | Tidak (hanya baca) | Tidak perlu | Tidak perlu |

Setiap perubahan data karyawan (tambah, ubah, profil sendiri, import, penerapan terjadwal, hapus, identitas) juga menulis satu baris `employee_history` dalam transaksi yang sama: field, nilai sebelum dan sesudah (terenkripsi; data identitas hanya nama field), tanggal berlaku, alasan, sumber, dan pelaku. Ubah, hapus, dan identitas mewajibkan alasan; tanggal berlaku tidak boleh di masa depan.

Data identitas (NIK, NPWP, BPJS, PTKP, rekening) ada di tabel `employee_identities`, terpisah dari `employees`, sehingga tidak ikut daftar, export karyawan, atau event; hanya export identitas yang membawanya. Isinya terenkripsi dengan `APP_KEY`; `nik_index` adalah HMAC per tenant untuk menolak NIK ganda di antara karyawan yang tidak Berhenti.

### Fondasi platform (Task 001)

| Aturan | Penerapan |
|---|---|
| Audit hanya bertambah | Trigger di database tenant menolak `UPDATE`, `DELETE`, dan `TRUNCATE` pada `audit_events` |
| Isi audit | `tenant_id`, `actor_user_id` dan `actor_sub`, `action`, `subject`, `correlation_id`, `causation_id` (satu per request, ikut ke job) |
| Kebijakan nilai | `meta` menyebut apa yang berubah, bukan nilainya; yang disimpan hanya pengenal, filter export, dan keperluan yang ditulis pengekspor data identitas. Untuk perubahan data karyawan, identitas, izin, dan tautan akun, `before_hash` dan `after_hash` menyimpan sidik jari data sebelum dan sesudahnya: HMAC-SHA256 berkunci `APP_KEY`, berbeda di tiap tenant; nilainya sendiri tidak disimpan. Import menyidik semua data yang diubah berkas itu sekaligus. Baca, export, undangan, dan pencabutan akses tidak punya sidik. Setelah `APP_KEY` diganti, sidik lama hanya bisa dibandingkan sesamanya |
| Relay outbox | `shared/events/relay.rs` mengirim isi `outbox_events` tiap tenant ke `HRMS_WEBHOOK_URL` setiap menit (`outbox:relay`). Berurutan per tenant, sedikitnya sekali; gagal dicoba lagi dengan jeda 1, 2, 4 … 60 menit dan setelah 10 kali disisihkan (`failed_at`) sampai `outbox:retry`. Tanpa URL, event tetap menunggu |
| Database tertinggal migration | Dianggap belum siap: `503` |
| Transport database produksi | Aplikasi tidak mau boot bila `TENANCY_DB_SSLMODE` bukan `verify-full` |
| Webhook tanda tangan | `POST /api/v1/hrms/integrations/webhooks/{provider}` tanpa sign-in: HMAC-SHA256 berkunci `HRMS_ESIGN_WEBHOOK_SECRET` atas `timestamp.event_id.body`, toleransi 300 detik, throttle. Tanpa secret, atau provider lain, `404` |
| Route data | `src/testing/routes_tests.rs`: setiap route selain login, event SSO, webhook tanda tangan, mesin absensi, dan pilih organisasi harus di balik sign-in terverifikasi dan `resolve_workspace`; `/iclock/*` hanya dibatasi throttle dan diakui lewat nomor seri (lihat [rancangan](../superpowers/specs/2026-12-15-penerima-adms-dan-connector-design.md)); route `/api/v1/hrms/*` di balik `resolve_bearer_workspace` dan throttle |
| API bearer | `GET /api/v1/hrms/context` dan `/api/v1/hrms/employees` (daftar, profil, tambah, ubah, hapus, import, export, akses login, ajukan perubahan kerja) serta `POST /api/v1/hrms/organization/reporting-lines` di `routes/api.rs`. Token akses diperiksa ke userinfo SSO-AUTH pada setiap panggilan, tanpa session dan tanpa cache; `aud` harus client HRMS. Organisasi hanya dari token: tanpa organisasi `403 no_tenant`, lebih dari satu `409 multiple_tenants`. Semua error berbentuk `{error:{code,message,fields?},correlation_id}` (`shared/errors`, `api_errors`) dengan `Cache-Control: no-store`. Dibatasi 60 panggilan per menit. Setiap tulisan wajib `Idempotency-Key`: panggilan yang sama dijawab ulang dari `idempotency_keys` (`shared/events/idempotency.rs`), kunci yang sama untuk isi lain ditolak `409`, dan hanya keberhasilan yang disimpan |
| Konteks di frontend | `shared/composables/useWorkspace.ts`; alamat tanpa domain di `shared/api/routes.ts` |

Mutation platform tidak masuk `audit_events` milik HRMS, kecuali lepas tautan karyawan:

| Mutation | Audit | Event outbox | Idempotency | Transaksi |
|---|---|---|---|---|
| Sinkron akun saat sign-in | Tidak: data pusat, sumbernya SSO-AUTH | Tidak | `update_or_create` per `sub` | Per tulisan |
| Akun disuspend | Tidak: dicatat platform | Tidak | Menulis nilai yang sama | Satu tulisan |
| Akun dihapus | `employee.account_unlinked` per karyawan yang tertaut | Tidak | Aman diulang; anonimisasi terakhir | Per tenant |
| Cermin tenant dan membership | Tidak: observasi, bukan otorisasi | Tidak | Baris yang ada dipakai ulang | Per tulisan |
| Peran awal pada kunjungan pertama | Tidak: turunan dari membership platform | Tidak | Hanya saat pertama kali | Ya |
| Pilih organisasi | Tidak: hanya session | Tidak | Menulis nilai yang sama | Tidak perlu |

### Yang belum dipenuhi (§7 dan §9)

- Dari `openapi_hrms_core.yaml` yang dilayani: `/context`, `/employees` (termasuk `employment-changes`), `/organization/reporting-lines`, dan tiga tulisan `/attendance`. Belum ada tes yang mencocokkan router dengan OpenAPI; tes kontrak yang ada mencocokkan alamat frontend dengan router.
- `shared/errors` baru berisi bentuk error API, `shared/notifications` berisi lonceng di dalam aplikasi dan email sebagai saluran kedua (status, coba ulang, dan kirim ulang di `notification_deliveries`; push belum ada); komponen `feedback/` baru `Notice` dan `ConfirmDialog`.
- Fake clock belum dipakai pada tes service.
