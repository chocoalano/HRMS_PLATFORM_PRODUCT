# Enterprise Cloud HRMS — Product, Architecture, API & Delivery Documentation

Paket dokumentasi teknis dan produk lengkap untuk sistem **Enterprise Cloud HRMS** yang mencakup 8 modul utama (Core HR, Time & Attendance, ESS, ATS, Performance Management, LMS, HR Analytics/Compliance, dan Integrasi Ekosistem/Payroll).

## Struktur Paket File

1. **`01_PRD/PRD_Enterprise_HRMS_Lengkap.md`**
   - Visi produk, arsitektur multi-tenant, dan persona pengguna.
   - Spesifikasi fungsional mendetail (User Stories, Business Rules, Edge Cases, Acceptance Criteria) untuk seluruh 8 modul utama.
   - Spesifikasi kebutuhan non-fungsional (Keamanan UU PDP, Enkripsi AES-256, Performa, SLA, Offline Sync).
2. **`02_ERD_and_Database/ERD_Diagram.mmd`**
   - Kode diagram Entity Relationship Diagram (Mermaid.js) lengkap untuk seluruh 35+ entitas.
3. **`02_ERD_and_Database/Data_Dictionary.md`**
   - Kamus data mendetail (tipe kolom, constraint, indeks, dan deskripsi bisnis setiap tabel).
4. **`02_ERD_and_Database/schema_postgresql.sql`**
   - Target logical DDL PostgreSQL dengan UUID, ENUM, JSONB, index, control-plane event tables, dan append-only audit trigger. Physical provisioning/migration tetap dijalankan oleh SSO-AUTH tenant provisioner.
5. **`03_API_Specifications/openapi_hrms_core.yaml`**
   - Spesifikasi OpenAPI 3.0 untuk endpoint utama (Live Attendance, Time Off, Overtime, Approval Engine, dan Payroll Sync).

6. **`01_PRD/Discovery_Requirements_Traceability_100.md`**
   - Matriks canonical Q1–Q100 yang memetakan pertanyaan discovery ke capability, data, workflow, kontrol akses, acceptance metric, dan fase implementasi.
   - Menjadi checklist wajib saat discovery dan sign-off; jawaban klien disimpan sebagai konfigurasi/policy tenant, bukan asumsi global.

7. **`TASKS/README.md` dan `TASKS/{Judul_Tugas}_{increments}/README.md`**
   - Task delivery catalog dari fondasi platform sampai migrasi dan go-live.
   - Setiap task wajib memiliki fondasi, masterdata, logika bisnis, integrasi/pelaporan, goals penerapan, acceptance, dan panduan penggunaan.

8. **`04_Architecture/Domain_Modular_Architecture.md`**
   - Kontrak arsitektur backend domain-first dengan service/repository pattern.
   - Kontrak arsitektur frontend domain-first dengan pages/components/composables/api/types per domain.
   - Mapping struktur runtime saat ini, aturan dependency, migration roadmap, dan quality gates.

9. **`05_Operations/Runbook_Staging_Produksi.md`**
   - Cara membangun, mengonfigurasi, memasang, memperbarui, dan mencadangkan platform SSO dan HRMS, serta daftar periksa sebelum go-live.

## Status produk saat ini

| Area | Kondisi |
|---|---|
| SSO, workspace, tenant context | Fondasi runtime tersedia sebagian; tetap bergantung pada SSO-AUTH |
| Employee master, linking, import/export | Runtime tersedia sebagian |
| Akses login karyawan (undang, cabut) lewat SSO-AUTH | Runtime tersedia; perlu `tenants:migrate` dan queue worker (PRD §4.6) |
| Permission/RBAC dan audit | Fondasi tersedia; audit immutable/export control perlu penyelesaian |
| Attendance, shift, leave, overtime | Runtime tersedia sebagian; task 004–005 mencatat yang belum ada |
| ESS, approval, notifications | Fondasi UI/permission tersedia; workflow target task 006 |
| Payroll, reimbursement, kasbon | Simulasi payroll tersedia; pembayaran, reimbursement, dan kasbon target task 007 |
| ATS, onboarding, documents | Target design; task 008 |
| Performance dan LMS | Target design; task 009 |
| Analytics, audit, integrations | Design/API tersedia; implementation bertahap task 010 |
| Migration, adoption, support, go-live | Discovery dan evidence wajib; task 011 |
| Domain-modular backend/frontend | Target architecture; runtime saat ini masih horizontal dan perlu ekstraksi bertahap |

Dokumen enterprise adalah **target design**, sedangkan folder `TASKS` adalah execution backlog yang mengikat rancangan ke acceptance dan penggunaan. Tidak ada task yang boleh ditutup hanya karena UI atau tabel sudah dibuat.

## Source of truth dan boundary

PRD adalah canonical owner untuk product scope, tenancy, SSO, security, provisioning, operations, UI/UX, delivery plan, test evidence, dan readiness. ERD/Data Dictionary/DDL adalah canonical logical data design. OpenAPI adalah canonical service boundary. Untuk identity, tenant registry, membership, app access, provisioning, database lifecycle, dan runtime role, source of truth tetap SSO-AUTH.

Domain boundaries, service/repository pattern, frontend grouping, dependency rules, dan migration sequence adalah canonical di [Domain-Modular Architecture](04_Architecture/Domain_Modular_Architecture.md).

HRMS tidak membuat tenant/login sendiri dan tidak boleh menggunakan `companies` pada schema target sebagai tenant kedua. Semua domain task wajib menghormati tenant public UUID, server-derived scope, no cross-domain direct write, idempotency, outbox/inbox, audit, dan privacy controls.

## Dokumentasi penggunaan

1. Mulai dari [TASKS/README.md](TASKS/README.md) untuk urutan delivery dan status.
2. Baca task dossier sesuai fase dan dependensi.
3. Gunakan [Q1–Q100 traceability](01_PRD/Discovery_Requirements_Traceability_100.md) saat discovery dan sign-off.
4. Gunakan OpenAPI/ERD untuk implementasi teknis dan PRD untuk keputusan produk/policy.
5. Untuk identity, tenant, app-access, dan provisioning, rujuk langsung core SSO-AUTH.
