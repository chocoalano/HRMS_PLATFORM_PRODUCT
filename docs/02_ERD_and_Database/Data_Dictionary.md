# KAMUS DATA (DATA DICTIONARY) — ENTERPRISE CLOUD HRMS

Arsitektur logical menggunakan **PostgreSQL 16+**, penamaan `snake_case`, primary key `UUID` (v4/v7), JSONB untuk aturan dinamis, dan scope company/branch bila dimiliki platform core. Isolasi tenant berasal dari `SSO-AUTH Tenant.public_id` dan physical database/schema per tenant; `company_id` bukan tenant identity.

> **Canonical design notice:** Kamus ini adalah logical target model untuk capability Q1–Q100, bukan migration runtime yang dapat dieksekusi langsung. Tenant canonical tetap `SSO-AUTH Tenant.public_id`; `company_id` dan `branch_id` hanya boleh dipakai sesuai ownership platform/core yang telah disepakati. Physical schema harus mengikuti tenant provisioning dan migration HRMS.

---

## Klaster 1: Core HR, Organisasi & Siklus Hidup Karyawan

### 1.1 `companies` (Logical company reference; bukan tenant registry SSO-AUTH)
| Kolom | Tipe Data | Constraint | Deskripsi |
| :--- | :--- | :--- | :--- |
| `id` | `UUID` | `PRIMARY KEY` | Identifier unik perusahaan (tenant). |
| `name` | `VARCHAR(200)` | `NOT NULL` | Nama resmi badan usaha (PT/CV). |
| `npwp` | `VARCHAR(30)` | `UNIQUE, NOT NULL` | Nomor Pokok Wajib Pajak perusahaan. |
| `bpjs_tk_code` | `VARCHAR(50)` | `NULL` | Nomor NPP BPJS Ketenagakerjaan perusahaan. |
| `bpjs_kes_code` | `VARCHAR(50)` | `NULL` | Nomor Badan Usaha BPJS Kesehatan. |
| `subscription_tier` | `VARCHAR(50)` | `NOT NULL` | Paket langganan (`ESSENTIAL`, `PLUS`, `ENTERPRISE`). |
| `settings` | `JSONB` | `DEFAULT '{}'` | Konfigurasi umum (zona waktu default, format NIK otomatis). |
| `created_at` | `TIMESTAMPTZ` | `DEFAULT NOW()` | Waktu pembuatan tenant. |

### 1.2 `branches` (Kantor Cabang & Lokasi Geofencing)
| Kolom | Tipe Data | Constraint | Deskripsi |
| :--- | :--- | :--- | :--- |
| `id` | `UUID` | `PRIMARY KEY` | Identifier cabang. |
| `company_id` | `UUID` | `FK -> companies.id` | Relasi ke perusahaan induk. |
| `code` | `VARCHAR(30)` | `NOT NULL` | Kode cabang (misal: `JKT-HQ`, `SBY-01`). |
| `name` | `VARCHAR(150)` | `NOT NULL` | Nama lokasi cabang/proyek. |
| `address` | `TEXT` | `NULL` | Alamat lengkap fisik cabang. |
| `latitude` | `DECIMAL(10,8)` | `NOT NULL` | Koordinat lintang pusat lokasi. |
| `longitude` | `DECIMAL(11,8)` | `NOT NULL` | Koordinat bujur pusat lokasi. |
| `geofence_radius_meters` | `INTEGER` | `DEFAULT 100` | Radius maksimal absensi WFO dalam satuan meter. |
| `timezone` | `VARCHAR(50)` | `DEFAULT 'Asia/Jakarta'` | Zona waktu lokal (`Asia/Jakarta`, `Asia/Makassar`, `Asia/Jayapura`). |

### 1.3 `departments` (Divisi & Departemen Hierarkis)
| Kolom | Tipe Data | Constraint | Deskripsi |
| :--- | :--- | :--- | :--- |
| `id` | `UUID` | `PRIMARY KEY` | Identifier departemen. |
| `company_id` | `UUID` | `FK -> companies.id` | Relasi ke perusahaan. |
| `parent_department_id` | `UUID` | `FK -> departments.id (NULL)` | Self-referencing FK untuk sub-departemen. |
| `code` | `VARCHAR(30)` | `NOT NULL` | Kode departemen (misal: `ENG`, `HRGA`, `FIN`). |
| `name` | `VARCHAR(150)` | `NOT NULL` | Nama departemen. |

### 1.4 `job_positions` (Jabatan & Jenjang Level)
| Kolom | Tipe Data | Constraint | Deskripsi |
| :--- | :--- | :--- | :--- |
| `id` | `UUID` | `PRIMARY KEY` | Identifier jabatan. |
| `company_id` | `UUID` | `FK -> companies.id` | Relasi ke perusahaan. |
| `title` | `VARCHAR(150)` | `NOT NULL` | Nama jabatan (misal: *Senior Backend Engineer*). |
| `job_level` | `INTEGER` | `NOT NULL` | Tingkat hierarki numerik (`1`=Staff, `2`=Supervisor, `3`=Manager, `4`=VP/Director). |

### 1.5 `employees` (Data Induk Karyawan)
| Kolom | Tipe Data | Constraint | Deskripsi |
| :--- | :--- | :--- | :--- |
| `id` | `UUID` | `PRIMARY KEY` | Identifier unik karyawan. |
| `company_id` | `UUID` | `FK -> companies.id` | Relasi multi-tenant. |
| `employee_code` | `VARCHAR(50)` | `NOT NULL` | Nomor Induk Karyawan (unik per `company_id`). |
| `manager_id` | `UUID` | `FK -> employees.id (NULL)` | Atasan langsung (*solid line reporting*). |
| `branch_id` | `UUID` | `FK -> branches.id` | Lokasi penempatan kerja utama. |
| `department_id` | `UUID` | `FK -> departments.id` | Departemen karyawan. |
| `job_position_id` | `UUID` | `FK -> job_positions.id` | Jabatan karyawan. |
| `full_name` | `VARCHAR(200)` | `NOT NULL` | Nama lengkap sesuai KTP. |
| `email` | `VARCHAR(150)` | `UNIQUE, NOT NULL` | Email login sistem. |
| `phone` | `VARCHAR(30)` | `NULL` | Nomor ponsel aktif (WhatsApp/SMS). |
| `nik_encrypted` | `TEXT` | `NOT NULL` | Nomor Induk Kependudukan terenkripsi AES-256. |
| `npwp_encrypted` | `TEXT` | `NULL` | Nomor NPWP terenkripsi AES-256. |
| `bpjs_kes_number` | `VARCHAR(30)` | `NULL` | Nomor kepesertaan BPJS Kesehatan. |
| `bpjs_tk_number` | `VARCHAR(30)` | `NULL` | Nomor kepesertaan BPJS Ketenagakerjaan. |
| `ptkp_status` | `VARCHAR(10)` | `DEFAULT 'TK/0'` | Status pajak (`TK/0`, `TK/1`, `K/0`, `K/1`, `K/2`, `K/3`). |
| `bank_name` | `VARCHAR(100)` | `NULL` | Nama bank penerima gaji. |
| `bank_account_encrypted` | `TEXT` | `NULL` | Nomor rekening terenkripsi AES-256. |
| `bank_holder_name` | `VARCHAR(150)` | `NULL` | Nama pemilik rekening bank. |
| `employment_status` | `VARCHAR(30)` | `NOT NULL` | `PROBATION`, `PKWT`, `PKWTT`, `INTERN`, `RESIGNED`, `TERMINATED`. |
| `is_flexible_location` | `BOOLEAN` | `DEFAULT FALSE` | Jika `TRUE`, karyawan bebas absen GPS di luar radius cabang (*field worker*). |
| `join_date` | `DATE` | `NOT NULL` | Tanggal pertama masuk kerja. |
| `end_contract_date` | `DATE` | `NULL` | Tanggal berakhir kontrak (wajib jika `PKWT` atau `PROBATION`). |
| `resign_date` | `DATE` | `NULL` | Tanggal efektif berhenti bekerja. |

### 1.6 `employee_career_histories` (Riwayat Perubahan Status & Mutasi)
| Kolom | Tipe Data | Constraint | Deskripsi |
| :--- | :--- | :--- | :--- |
| `id` | `UUID` | `PRIMARY KEY` | Identifier riwayat karier. |
| `employee_id` | `UUID` | `FK -> employees.id` | Karyawan terkait. |
| `movement_type` | `VARCHAR(30)` | `NOT NULL` | `HIRED`, `PROMOTION`, `MUTATION`, `DEMOTION`, `CONTRACT_RENEWAL`, `TERMINATION`. |
| `old_branch_id` | `UUID` | `NULL` | Cabang sebelumnya. |
| `new_branch_id` | `UUID` | `NULL` | Cabang baru. |
| `old_department_id` | `UUID` | `NULL` | Departemen sebelumnya. |
| `new_department_id` | `UUID` | `NULL` | Departemen baru. |
| `old_position_id` | `UUID` | `NULL` | Jabatan sebelumnya. |
| `new_position_id` | `UUID` | `NULL` | Jabatan baru. |
| `old_status` | `VARCHAR(30)` | `NULL` | Status kepegawaian lama. |
| `new_status` | `VARCHAR(30)` | `NULL` | Status kepegawaian baru. |
| `effective_date` | `DATE` | `NOT NULL` | Tanggal efektif berlaku (dasar perhitungan gaji prorata). |
| `notes` | `TEXT` | `NULL` | Catatan SK/keputusan manajemen. |

### 1.7 `employee_documents` & `document_templates`
* **`document_templates`**: `id`, `company_id`, `name`, `category`, `html_template` (berisi tag dinamis), `requires_esign` (`BOOLEAN`).
* **`employee_documents`**: `id`, `employee_id`, `template_id (NULL)`, `doc_type` (`KTP`, `CONTRACT`, `SP1`, `KITAS`, `NDA`), `title`, `file_url`, `expiry_date`, `esign_status` (`NONE`, `PENDING`, `SIGNED`, `DECLINED`), `esign_external_id`.

### 1.8 `company_assets`
* `id`, `company_id`, `employee_id (NULL)`, `asset_code`, `category`, `asset_name`, `serial_number`, `assigned_date`, `returned_date`, `status` (`AVAILABLE`, `ASSIGNED`, `MAINTENANCE`, `LOST`).

---

## Klaster 2: Time, Attendance, Shift & Time Off

### 2.1 `shifts` & `employee_schedules`
* **`shifts`**: `id`, `company_id`, `code`, `name`, `start_time (TIME)`, `end_time (TIME)`, `break_duration_minutes (INT)`, `late_tolerance_minutes (INT)`, `is_overnight (BOOLEAN)`.
* **`employee_schedules`**: `id`, `employee_id`, `shift_id`, `schedule_date (DATE)`, `is_day_off (BOOLEAN)`, `is_national_holiday (BOOLEAN)`. *(Unique constraint pada `employee_id, schedule_date`)*.

### 2.2 `attendance_logs` (Catatan Kehadiran Harian)
| Kolom | Tipe Data | Constraint | Deskripsi |
| :--- | :--- | :--- | :--- |
| `id` | `UUID` | `PRIMARY KEY` | Identifier log kehadiran. |
| `employee_id` | `UUID` | `FK -> employees.id` | Karyawan terkait. |
| `schedule_id` | `UUID` | `FK -> employee_schedules.id` | Jadwal shift acuan hari tersebut. |
| `attendance_date` | `DATE` | `NOT NULL` | Tanggal kerja logis (mengikuti tanggal mulai shift). |
| `clock_in_time` | `TIMESTAMPTZ` | `NULL` | Waktu masuk aktual. |
| `clock_in_lat` | `DECIMAL(10,8)` | `NULL` | Latitude saat clock-in. |
| `clock_in_lng` | `DECIMAL(11,8)` | `NULL` | Longitude saat clock-in. |
| `clock_in_photo_url` | `TEXT` | `NULL` | URL foto selfie terverifikasi. |
| `clock_in_source` | `VARCHAR(30)` | `NOT NULL` | `MOBILE_GPS`, `BIOMETRIC_MACHINE`, `WEB_ESS`, `MANUAL_CORRECTION`. |
| `clock_out_time` | `TIMESTAMPTZ` | `NULL` | Waktu pulang aktual. |
| `clock_out_lat` | `DECIMAL(10,8)` | `NULL` | Latitude saat clock-out. |
| `clock_out_lng` | `DECIMAL(11,8)` | `NULL` | Longitude saat clock-out. |
| `clock_out_photo_url` | `TEXT` | `NULL` | URL foto selfie pulang. |
| `late_minutes` | `INTEGER` | `DEFAULT 0` | Total menit keterlambatan setelah dikurangi toleransi. |
| `early_leave_minutes` | `INTEGER` | `DEFAULT 0` | Total menit pulang lebih awal. |
| `work_duration_minutes` | `INTEGER` | `DEFAULT 0` | Durasi kerja bersih (dikurangi jam istirahat). |
| `status` | `VARCHAR(30)` | `NOT NULL` | `PRESENT`, `LATE`, `HALF_DAY`, `ABSENT`, `ON_LEAVE`, `DAY_OFF`. |

### 2.3 `time_off_policies`, `time_off_balances` & `time_off_requests`
* **`time_off_policies`**: `id`, `company_id`, `code`, `name`, `is_paid (BOOLEAN)`, `default_annual_quota (DECIMAL)`, `accrual_method` (`UPFRONT`, `MONTHLY`), `min_service_months (INT)`, `allow_carry_over (BOOLEAN)`, `max_carry_over_days (DECIMAL)`, `carry_over_expiry_month (INT)`.
* **`time_off_balances`**: `id`, `employee_id`, `policy_id`, `period_year (INT)`, `initial_quota (DECIMAL)`, `accrued_quota (DECIMAL)`, `used_quota (DECIMAL)`, `expired_quota (DECIMAL)`.
* **`time_off_requests`**: `id`, `employee_id`, `policy_id`, `start_date (DATE)`, `end_date (DATE)`, `total_days (DECIMAL)`, `is_half_day (BOOLEAN)`, `reason (TEXT)`, `attachment_url (TEXT)`, `status` (`PENDING`, `APPROVED`, `REJECTED`, `CANCELLED`).

### 2.4 `overtime_requests` (Pengajuan & Kalkulasi Lembur)
| Kolom | Tipe Data | Constraint | Deskripsi |
| :--- | :--- | :--- | :--- |
| `id` | `UUID` | `PRIMARY KEY` | Identifier pengajuan lembur. |
| `employee_id` | `UUID` | `FK -> employees.id` | Karyawan yang lembur. |
| `overtime_date` | `DATE` | `NOT NULL` | Tanggal pelaksanaan lembur. |
| `overtime_type` | `VARCHAR(20)` | `NOT NULL` | `BEFORE_SHIFT`, `AFTER_SHIFT`, `HOLIDAY_OVERTIME`. |
| `start_time` | `TIMESTAMPTZ` | `NOT NULL` | Jam mulai lembur. |
| `end_time` | `TIMESTAMPTZ` | `NOT NULL` | Jam selesai lembur. |
| `actual_minutes` | `INTEGER` | `NOT NULL` | Durasi lembur aktual dalam menit. |
| `multiplier_hours` | `DECIMAL(6,2)` | `NOT NULL` | Hasil konversi jam pengali sesuai rumus PP 35/2021 (misal: 2 jam aktual hari kerja = `3.50` jam pengali). |
| `reason` | `TEXT` | `NOT NULL` | Alasan/tugas lembur. |
| `status` | `VARCHAR(20)` | `DEFAULT 'PENDING'` | `PENDING`, `APPROVED`, `REJECTED`. |

---

## Klaster 3: ESS Financials & Komunikasi

* **`reimbursement_policies`**: `id`, `company_id`, `category_name`, `max_limit_per_claim (DECIMAL)`, `max_limit_per_year (DECIMAL)`, `eligible_job_levels (JSONB)`.
* **`reimbursements`**: `id`, `employee_id`, `policy_id`, `transaction_date`, `claimed_amount (DECIMAL)`, `approved_amount (DECIMAL)`, `receipt_url`, `description`, `status` (`PENDING`, `APPROVED`, `REJECTED`, `PAID`).
* **`cash_advances`**: `id`, `employee_id`, `principal_amount (DECIMAL)`, `tenor_months (INT)`, `reason`, `status` (`PENDING`, `APPROVED`, `REJECTED`, `DISBURSED`, `SETTLED`).
* **`cash_advance_installments`**: `id`, `cash_advance_id`, `installment_number (INT)`, `cutoff_period (VARCHAR)`, `installment_amount (DECIMAL)`, `is_deducted (BOOLEAN)`.
* **`ewa_transactions`**: `id`, `employee_id`, `cutoff_period`, `withdrawn_amount (DECIMAL)`, `admin_fee (DECIMAL)`, `external_ref_id`, `withdrawn_at`.
* **`payslips`**: `id`, `employee_id`, `period_year (INT)`, `period_month (INT)`, `gross_income_encrypted (TEXT)`, `net_pay_encrypted (TEXT)`, `payslip_pdf_url`, `tax_1721a1_pdf_url`, `published_at`.
* **`announcements`** & **`announcement_reads`**: Menyimpan konten pengumuman, filter target `JSONB`, dan log `read_at` per karyawan.

---

## Klaster 4: Recruitment (ATS) & Onboarding

* **`job_requisitions`**: `id`, `company_id`, `department_id`, `job_position_id`, `title`, `employment_type`, `headcount_needed`, `job_description`, `status` (`DRAFT`, `OPEN`, `ON_HOLD`, `CLOSED`).
* **`candidates`**: `id`, `requisition_id`, `full_name`, `email`, `phone`, `resume_url`, `source_portal`, `pipeline_stage` (`APPLIED`, `SCREENING`, `HR_INTERVIEW`, `USER_INTERVIEW`, `OFFERING`, `HIRED`, `REJECTED`), `evaluations (JSONB)`, `converted_employee_id (FK -> employees.id)`.
* **`onboarding_tasks`**: `id`, `employee_id`, `assigned_department` (`HR`, `IT`, `GA`, `EMPLOYEE`), `task_title`, `due_date`, `is_completed (BOOLEAN)`, `completed_at`.

---

## Klaster 5: Performance Management & LMS

* **`performance_cycles`**: `id`, `company_id`, `name`, `start_date`, `end_date`, `kpi_weight (DECIMAL)`, `competency_360_weight (DECIMAL)`, `status`.
* **`employee_goals`**: `id`, `cycle_id`, `employee_id`, `goal_type` (`KPI`, `OKR`), `title`, `metric_unit`, `weight_percentage (DECIMAL)`, `target_value (DECIMAL)`, `actual_value (DECIMAL)`, `calculation_method` (`HIGHER_BETTER`, `LOWER_BETTER`, `BINARY`), `achieved_score (DECIMAL)`.
* **`appraisal_360_reviews`**: `id`, `cycle_id`, `reviewee_id`, `reviewer_id`, `relationship` (`SELF`, `MANAGER`, `PEER`, `SUBORDINATE`), `competency_ratings (JSONB)`, `weighted_score (DECIMAL)`, `is_anonymous (BOOLEAN)`, `submitted_at`.
* **`talent_calibrations`**: `id`, `cycle_id`, `employee_id`, `raw_performance_score`, `calibrated_performance_score`, `potential_score`, `nine_box_quadrant` (`STAR`, `HIGH_POTENTIAL`, `CORE_PLAYER`, `UNDERPERFORMER`, dll.), `calibrated_by`.
* **`one_on_one_meetings`**: `id`, `manager_id`, `employee_id`, `meeting_date`, `agenda`, `discussion_notes`, `action_items (JSONB)`.
* **`lms_courses`**, **`lms_modules`**, **`lms_enrollments`**: Mengelola kurikulum, materi video/PDF, skor kuis, status kelulusan, dan URL sertifikat digital.

---

## Klaster 6: Governance, Approval Engine & Payroll Bridge

* **`roles`** & **`employee_roles`**: Pengaturan izin granular (`permissions JSONB`) dan cakupan cabang (`branch_scope JSONB`).
* **`approval_workflows`** & **`approval_logs`**: Definisi tahapan *approver* dinamis dan riwayat persetujuan polimorfik (`reference_type`, `reference_id`).
* **`payroll_cutoff_periods`** & **`payroll_sync_variables`**: Tabel agregasi terkunci yang menyuplai variabel matang ke mesin penggajian dan PPh 21.
* **`webhook_subscriptions`** & **`audit_logs`**: Manajemen integrasi eksternal dan jejak audit permanen (*immutable*).

---

## Klaster 7: Boundary Platform, Tenancy, dan Identity

Entity berikut menjelaskan boundary dan referensi logical. Entity `platform_*` berada pada SSO-AUTH/core atau direferensikan melalui opaque ID; HRMS tidak membuat foreign key lintas database.

### 7.1 Central HRMS

| Entity | Kolom minimum | Aturan |
|---|---|---|
| `users` | `id`, `sub`, `name`, `email`, `email_verified`, `suspended`, `deleted_at` | `sub` unik; tidak ada password lokal; account sync berasal dari SSO-AUTH. |
| `tenants` | `id`, `sso_tenant_id`, `slug`, `name`, `database_name`, `status` | Mirror tenant SSO; `sso_tenant_id` UUID unik dan immutable; bukan registry authority. |
| `tenant_users` | `tenant_id`, `user_id`, `last_seen_at`, `revoked_at` | Mirror observasi membership; bukan pengganti SSO authorization. |
| `sessions`, `cache`, `cache_locks`, `jobs`, `failed_jobs` | framework fields | Tetap central agar grant `sso-sas`, locks, queue, dan session tidak ikut berpindah tenant. |

### 7.2 Tenant HRMS

| Entity | Kolom minimum | Aturan |
|---|---|---|
| `tenancy.tenant_identity` | `tenant_id` (UUID), `database_id`, `identity_version`, `created_at` | Milik platform, di schema `tenancy` (bukan `hrms`), satu baris per database; HRMS hanya `SELECT`. |
| `tenant_policy_versions` | `policy_type`, `scope_type`, `scope_id`, `version`, `effective_from`, `effective_to`, `config` | Semua aturan attendance, leave, overtime, reimbursement, approval, export, dan payroll effective-dated. |
| `employee_access` | `tenant_id`, `employee_id`, `email`, `sub` (akun yang sedang dicabut), `status` (`invited`, `failed`, `revoking`, `revoked`, `revoke_failed`), `message`, `created_at`, `updated_at` | Status akses login per karyawan (satu baris). `Aktif` diturunkan dari `employees.user_id`. Tidak menyimpan client secret atau token. |
| `audit_events` | `tenant_id`, `actor_sub`, `actor_user_id`, `action`, `subject_type`, `subject_id`, `before_hash`, `after_hash`, `meta`, `correlation_id`, `created_at` | Append-only, ditegakkan trigger di database tenant. `before_hash`/`after_hash` adalah HMAC data sebelum dan sesudah; nilainya tidak disimpan. |
| `data_access_events` | `audit_event_id`, `purpose`, `fields`, `export_id`, `destination` | Mencatat akses/export field sensitif. |
| `outbox_events` | `event_id`, `tenant_id`, `tenant_public_id`, `name` (memuat versi), `subject`, `payload`, `correlation_id`, `actor_sub`, `occurred_at`, `published_at`, `attempts`, `next_attempt_at`, `failed_at`, `last_error` | Atomic dengan domain write. Relay mengirim ke webhook; `failed_at` terisi setelah 10 kegagalan (dead letter). |
| `inbox_events` | `event_id`, `consumer`, `received_at`, `processed_at`, `status`, `error` | Idempotency consumer untuk event SSO/integrasi. |
| `migrations` | tabel bawaan framework, satu per schema (`core`, `hrms`) | Nama file migrasi tenant yang sudah dijalankan beserta batch-nya. Diisi platform saat migrasi; role runtime hanya boleh `SELECT`. |

### 7.3 Physical database rules

- Nama database: `TENANCY_PREFIX_tenant_<uuid tanpa hyphen>`, dibentuk hanya dari UUID SSO-AUTH.
- Schema aplikasi: `hrms`; role runtime: `<prefix>_t<uuid_hex>_hrms`.
- Platform membuat database, owner role, schema, migration, runtime role, privilege, dan `LOGIN`/`NOLOGIN` state.
- Runtime role tidak memiliki `CREATEDB`, `CREATEROLE`, `ALTER ROLE`, atau akses schema aplikasi lain. `CONNECT` ke database lain dan `PUBLIC CONNECT` harus diaudit.
- Semua domain row tetap memiliki `tenant_id`/tenant context sebagai defence in depth meskipun database sudah satu tenant.
- Tidak ada cross-database foreign key atau transaksi lintas database. `user_id`, `actor_user_id`, `tenant_public_id`, `company_id`, `branch_id`, dan `site_id` lintas boundary adalah opaque references.
- Request tanpa tenant context, tenant tidak aktif, database tidak siap, identity marker mismatch, atau permission tidak cukup harus gagal tertutup (`403`/`503` sesuai sebab).

## Klaster 8: Provisioning, Security, dan Operational Control Plane

### 8.1 Provisioning state machine

Tenant: `requested` → `provisioning` → `active` atau `failed`, `suspended` bila ditangguhkan; aplikasi per tenant punya `disabled` sendiri. Provisioning dijalankan worker platform dan aman diulang dengan lock per UUID. Langkahnya: revoke `PUBLIC CONNECT`, create owner/database, verify marker, migrate `core`, migrate active app `hrms`, create runtime role/privilege, apply `LOGIN`/`NOLOGIN`, smoke test, lalu mark active. Tenant yang gagal tidak dihapus; retry melanjutkan pekerjaan yang kurang.

### 8.2 Security controls

| Layer | Control |
|---|---|
| Identity | SSO-AUTH OIDC/OAuth, `sub`, verified email, userinfo untuk access token opaque, RS256 untuk ID/event token, no local password. |
| Tenant | Server-derived tenant context dari SSO membership, bukan request input. |
| Runtime | Task-local scoped connection, no global active tenant, explicit context untuk job/spawn/lazy props. |
| Database | Per-tenant database, schema/role per app, marker, least privilege, `tenant_id` second layer. |
| Application | HRMS RBAC + scope company/branch/department, sensitive field masking, export grants. |
| Audit | Append-only `audit_events`, data access/export events, outbox/inbox correlation. |
| Secret | `TENANCY_SHARED_PASSWORD` hanya environment/secret manager, minimum 24 karakter, tidak masuk log/props/queue. |
| Transport | `hostssl`, `scram-sha-256`, `TENANCY_DB_SSLMODE=verify-full`, PostgreSQL private network. |

Shared password adalah residual risk yang harus dinyatakan. Jika password atau proses HRMS bocor, semua tenant pada server tersebut berpotensi terjangkau. Mitigasi wajib: database server khusus, restricted `pg_hba.conf`, secret manager, monitoring login role, rotation, dan audit privilege. `trust` tidak boleh digunakan untuk security verification.

### 8.3 Migration, backup, restore, dan deployment

- Central migrations: SSO-AUTH dan HRMS masing-masing pada repository/app-nya; tenant migrations dikompilasi ke dalam provisioner (SSO-AUTH) dengan `laravel::db::migrations!`.
- Tenant migration: format bawaan Laravel for Rust (schema builder) dijalankan migrator framework dengan `search_path` yang disiapkan platform, transaction per file, lock timeout 10 detik, forward-only, tanpa `down`, tanpa checksum.
- Backup central dan tenant terpisah. Restore selalu database baru, lalu validasi marker, owner, schema, tabel `migrations`, row count, privilege, dan smoke test sebelum cutover.
- Cutover restore membutuhkan maintenance window, pool termination, rollback plan, dan RPO/RTO evidence. Failover tidak boleh disebut siap sebelum diuji.
- Deployment: platform migration/provisioner/worker lebih dulu, kemudian HRMS migration/web/worker/scheduler. `queue:work` wajib production.
- Pre-production: secret/prefix/SSL, connection budget, migration folder, backup, tenant smoke test, audit privilege, observability, incident contact, support SLA, dan rollback.

### 8.4 Compatibility and test evidence

`laravel-tenancy-rust` 0.2 tidak digunakan karena membutuhkan framework 0.2 dan membuat password random yang bertentangan dengan registry/password SSO-AUTH. Adapter internal HRMS memakai `db::using_connection`, `ConnectionConfig::initialize`, dan task-local context.

Baseline 2026-12-10: platform `cargo test --workspace` 268 lulus, HRMS `cargo test` 236 lulus, format/clippy bersih pada PostgreSQL SCRAM. Coverage tenant isolation, marker, revoked tenant, permission isolation, import atomicity, dan export isolation ada. Yang belum terbukti: frontend TypeScript, real post-login page, background tenant jobs/cache, restore cutover/failover, load test, production monitoring, dan full cross-app API.

## Klaster 9: Discovery dan implementation traceability

Semua field/policy pada dictionary ini harus dirujuk oleh Q1–Q100 di [Discovery Requirements Traceability](../01_PRD/Discovery_Requirements_Traceability_100.md). Jawaban discovery disimpan dengan `question_id`, owner, scope, evidence, effective date, requirement ID, dan acceptance metric. Tidak ada default global untuk kebijakan yang belum diputuskan klien.
