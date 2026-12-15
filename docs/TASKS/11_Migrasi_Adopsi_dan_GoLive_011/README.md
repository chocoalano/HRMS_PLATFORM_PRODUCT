# Task 011 — Migrasi Data, Adopsi, Support, dan Go-Live

**Status:** `DISCOVERY_REQUIRED`  
**Fase:** P0–P4 release governance  
**Owner:** Client Implementation Lead + HR/IT/Finance PIC  
**Dependensi:** semua increment

## Architecture placement

- Backend owner: `src/shared/database`, `src/shared/events`, `src/shared/testing`, migration tooling, dan release checks.
- Frontend owner: `resources/js/shared/feedback`, `resources/js/shared/api`, role-based onboarding/help surfaces; domain UIs tetap dimiliki domain masing-masing.
- Acceptance memeriksa dependency graph/domain boundary, bukan hanya hasil migrasi data dan tampilan.

## Fondasi

- Discovery Q1–Q100 adalah input wajib; tidak boleh ada policy default yang tidak disetujui client.
- RACI, decision rights, data owner, support owner, target go-live, payroll cut-off, SLA, RPO/RTO, dan change control harus disepakati.
- Cutover memakai rehearsal, backup, freeze window, rollback, sign-off, hypercare, dan measurable success after 3 months.
- Data migration mengikuti tenant/company ownership dan tidak melakukan cross-tenant merge tanpa approval.

## Masterdata

- Source system catalog: Excel, ERP, payroll, attendance machine, document repository, ATS, learning.
- Field mapping/data dictionary, transformation rule, validation rule, duplicate key, null policy, sensitive field classification.
- Migration batch, row counts, checksum, reject/quarantine, sign-off, rollback snapshot.
- PIC/RACI, training audience, site/role cohort, support severity/SLA, incident/runbook.
- Go-live calendar: payroll cutoff, blackout/freeze, migration window, rollback deadline, hypercare window.

## Logika bisnis

1. Profile source data sebelum mapping; duplicate/incomplete/invalid data masuk quarantine.
2. Migrate dry-run → validate counts/quality → client sign-off → production batch → reconcile → close batch.
3. SSO tenant must be provisioned and app access ready before HR data becomes available.
4. P0 go-live minimum: SSO, employee master, attendance/leave/approval scope sesuai release, audit, isolation, support.
5. Critical incident saat clock-in/approval/payroll mengikuti severity, response/restore SLA, escalation, status communication.
6. Feature priority memakai MoSCoW; feature P2/P3 tidak boleh mengganggu P0 cutover.

## Integrasi & pelaporan

- Migration reports: completeness, duplicates, rejected rows, sensitive field coverage, mapping exceptions, reconciliation.
- Release reports: go/no-go checklist, test evidence, backup/restore, load/RPO/RTO, security/privilege audit, open defects.
- Adoption reports: active users, self-service rate, task completion, approval lead time, support tickets, training completion, failed login/sync.
- Support integration: incident channel, SLA clock, escalation tree, vendor/provider contact, problem management.
- External systems: ERP, payroll, attendance devices, SSO-AUTH, object storage, email/notification, e-sign.

## Goals penerapan

- Data migration disetujui berdasarkan quality/reconciliation evidence, bukan hanya row count.
- HR, IT, Finance, manager, field employee, dan executive memiliki training serta runbook sesuai persona.
- Go-live terjadi setelah payroll cutoff strategy, backup restore rehearsal, real SSO staging, tenant isolation, and support readiness pass.
- Setelah 3 bulan: admin hours, self-service rate, approval lead time, data error, payroll rework, adoption, and unresolved ticket targets terukur.

## Dokumentasi penggunaan

### Implementation Lead

1. Kumpulkan jawaban Q1–Q100 beserta owner/evidence/scope/effective date.
2. Bentuk RACI dan decision log.
3. Jalankan data profiling, mapping, dry-run, UAT, rehearsal, go/no-go.
4. Jadwalkan cutover setelah payroll cutoff; komunikasi freeze/rollback.

### PIC HR/IT/Finance

- HR sign-off employee/policy; IT sign-off SSO/integration/support; Finance sign-off payroll/reconciliation; business sign-off acceptance metric.

### End user

- Ikuti role-based training, gunakan sandbox, laporkan incident melalui channel resmi, dan jangan mengirim data sensitif melalui chat.

### Troubleshooting

- Migration reject: lihat row/quarantine reason, perbaiki source atau mapping, lalu rerun batch idempotent.
- SSO gagal: cek client callback, app access, tenant status, session/event worker.
- Attendance pagi bermasalah: aktifkan incident severity path, dokumentasikan evidence, dan gunakan fallback policy yang disetujui.
- Go-live tidak memenuhi gate: hold release, jangan mengubah data production manual, jalankan rollback/decision log.


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [ ] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [ ] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [ ] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [ ] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
