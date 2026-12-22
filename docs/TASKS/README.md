# HRMS Task Delivery Catalog

Task catalog ini adalah turunan eksekusi dari [PRD canonical](../01_PRD/PRD_Enterprise_HRMS_Lengkap.md), [ERD/Data Dictionary](../02_ERD_and_Database/Data_Dictionary.md), [OpenAPI](../03_API_Specifications/openapi_hrms_core.yaml), dan [traceability Q1–Q100](../01_PRD/Discovery_Requirements_Traceability_100.md).

Arsitektur implementasi wajib mengikuti [Domain-Modular Architecture](../04_Architecture/Domain_Modular_Architecture.md): backend memakai delivery → application service → domain/repository port → infrastructure repository, sedangkan frontend memakai `domains/{domain}/pages`, `components`, `composables`, `api`, `types`, dan `schemas`. UI primitives dan cross-cutting concern tetap di `shared`.

## Format folder

Setiap task memakai nama:

```text
{Judul_Tugas}_{increments}/README.md
```

Setiap dossier wajib memuat:

1. **Fondasi** — boundary SSO-AUTH, scope tenant/company/branch, dependency, permission, dan prerequisite.
2. **Masterdata** — entity, owner, status, effective date, source of truth, dan privacy classification.
3. **Logika bisnis** — workflow, policy, validation, exception, approval, idempotency, dan audit.
4. **Integrasi & pelaporan** — API/event, outbox/inbox, retry/DLQ, dashboard, export, dan reconciliation.
5. **Goals penerapan** — outcome terukur, acceptance criteria, dan target fase.
6. **Dokumentasi penggunaan** — langkah HR/admin/manager/employee/operator dan troubleshooting.

## Status

- `PARTIAL_RUNTIME`: fondasi sudah ada di runtime, tetapi belum lengkap.
- `DESIGN_READY`: rancangan dan kontrak siap diturunkan ke implementation task.
- `DISCOVERY_REQUIRED`: policy klien/evidence masih harus diputuskan.
- `PLANNED`: target fase berikutnya.

## Urutan delivery

| Increment | Folder | Status | Dependensi utama |
|---:|---|---|---|
| 001 | [Fondasi Platform SSO Tenancy](./01_Fondasi_Platform_SSO_Tenancy_001/) | `PARTIAL_RUNTIME` | SSO-AUTH |
| 002 | [Master Data Karyawan](./02_Master_Data_Karyawan_002/) | `PARTIAL_RUNTIME` | 001 |
| 003 | [Organisasi dan Siklus Hidup](./03_Organisasi_dan_Siklus_Hidup_003/) | `PARTIAL_RUNTIME` | 001, 002 |
| 004 | [Absensi Shift dan Lokasi](./04_Absensi_Shift_dan_Lokasi_004/) | `PARTIAL_RUNTIME` | 001–003 |
| 005 | [Cuti Izin dan Lembur](./05_Cuti_Izin_dan_Lembur_005/) | `PARTIAL_RUNTIME` | 003, 004 |
| 006 | [ESS Approval dan Notifikasi](./06_ESS_Approval_dan_Notifikasi_006/) | `PARTIAL_RUNTIME` | 001–005 |
| 007 | [Payroll Reimbursement dan Kasbon](./07_Payroll_Reimbursement_dan_Kasbon_007/) | `PARTIAL_RUNTIME` | 004–006 |
| 008 | [ATS Onboarding dan Dokumen](./08_ATS_Onboarding_dan_Dokumen_008/) | `PARTIAL_RUNTIME` | 002, 003, 006 |
| 009 | [Kinerja dan LMS](./09_Kinerja_dan_LMS_009/) | `PARTIAL_RUNTIME` | 003, 006 |
| 010 | [Analytics Audit dan Integrasi](./10_Analytics_Audit_dan_Integrasi_010/) | `DESIGN_READY` | semua domain terkait |
| 011 | [Migrasi Adopsi dan Go-Live](./11_Migrasi_Adopsi_dan_GoLive_011/) | `DISCOVERY_REQUIRED` | seluruh increment |

## Definition of done lintas task

Task tidak boleh dianggap selesai hanya karena tabel atau halaman sudah ada. Minimal harus tersedia: domain folder boundary, service use case, repository port/implementation, DTO/mapper, migration/ERD mapping, permission matrix, tenant isolation test, audit event, idempotency, API/event contract, error/empty/loading state, report/reconciliation, runbook penggunaan, migration rollback/compensation strategy, dan acceptance evidence.

Dependency rules yang harus diperiksa pada setiap task:

- handler tidak boleh query database atau memanggil repository implementation langsung;
- domain tidak boleh mengimpor HTTP/Inertia/Vue/SSO client;
- frontend domain tidak boleh mengimpor file internal domain lain;
- `shared` tidak boleh mengimpor domain;
- setiap mutation memiliki audit, event, idempotency, dan transaction decision;
- task menyebutkan lokasi backend/frontend target yang akan menjadi owner capability.

