# Task 010 — Analytics, Audit, Compliance, dan Integrasi

**Status:** `DESIGN_READY`  
**Fase:** P0–P4 lintas modul  
**Owner:** Data/Compliance/Integration  
**Dependensi:** seluruh domain yang dilaporkan

## Architecture placement

- Backend owner: `src/domains/analytics`, `src/domains/integrations`, serta `src/shared/audit` dan `src/shared/events`.
- Frontend owner: `resources/js/domains/analytics` dan `resources/js/domains/integrations`.
- Analytics membaca certified read model/public contract; tidak query repository internal domain secara langsung.

## Fondasi

- Certified metric catalog menjadi definisi tunggal untuk headcount, turnover, attendance, overtime, leave, payroll variance, hiring, performance, dan learning.
- RBAC memakai action (`view/create/update/approve/export/manage`) dan data scope (tenant/company/branch/department/self).
- Audit append-only, data access event, export grant, retention, masking, purpose, correlation/causation ID.
- Integrasi memakai versioned event envelope, outbox/inbox, idempotency, retry, DLQ, signed webhook, reconciliation.

## Masterdata

- Metric definition, data source, freshness, formula, owner, certification state.
- Report definition, allowlisted fields, filter/scope, schedule, output retention.
- Role/permission/scope, export grant, sensitive field classification, purpose.
- Integration connection, provider secret reference, webhook subscription, delivery status, event schema.
- Audit action/object taxonomy, retention/legal hold, incident/support record.

## Logika bisnis

1. Query/report selalu memakai server-derived tenant and scope; client filter tidak dapat memperluas hasil.
2. Sensitive export memerlukan permission, purpose, optional approval, watermark, expiry, dan alert.
3. Audit record tidak boleh update/delete; koreksi memakai compensating event.
4. Outbox ditulis atomik dengan domain mutation; inbox deduplicates event ID per consumer.
5. Webhook diverifikasi signature/timestamp/replay, lalu diproses async.
6. Report yang mempengaruhi payroll/legal harus certified dan memiliki freshness/source lineage.

## Integrasi & pelaporan

- API: `/reports/{report_id}/runs`, `/integrations/webhooks/{provider}`, domain endpoints, SSO events.
- Events: employee, attendance, timeoff, payroll, SSO account updated/suspended/restored/deleted/access changed.
- Integrasi target: accounting/ERP, attendance device, e-sign, notification provider, object storage, SSO-AUTH.
- Reports: executive dashboard, custom report, audit trail, export log, access anomaly, data reconciliation, integration health, DLQ.
- Observability: correlation ID, latency/error, queue age, webhook delivery, freshness, support incident SLA.

## Goals penerapan

- CEO/HR memperoleh laporan certified tanpa menggabungkan 4–5 Excel.
- Semua perubahan dan akses sensitif dapat ditelusuri actor/time/scope/purpose.
- Tenant/branch isolation terbukti pada read, write, export, report, background job, dan error path.
- Integrasi gagal dapat di-retry/reconcile tanpa duplicate business effect.

## Dokumentasi penggunaan

### HR/Executive

1. Pilih dashboard/report certified.
2. Isi filter dalam scope yang tersedia.
3. Periksa freshness, source lineage, dan purpose sebelum export.
4. Simpan report run ID untuk audit.

### Compliance/Security

- Review audit/event/export log, sensitive access, privilege audit, retention, incident, dan DLQ.

### Integration operator

- Kelola provider reference/secret, webhook subscription, retry failed delivery, dan reconciliation berdasarkan event ID.

### Troubleshooting

- Angka berbeda: cek metric version, freshness, cutoff snapshot, source lineage.
- Webhook gagal: cek signature, event ID, retry/DLQ, provider status.
- Export ditolak: cek role/scope/purpose/approval/field classification.


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [ ] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [ ] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [ ] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [ ] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
