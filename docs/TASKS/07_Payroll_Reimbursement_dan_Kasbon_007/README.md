# Task 007 — Payroll Bridge, Reimbursement, dan Kasbon

**Status:** `PARTIAL_RUNTIME`  
**Fase:** P3  
**Owner:** Finance + Payroll  
**Dependensi:** 004, 005, 006

## Yang sudah ada di runtime (2026-12-14)

Hanya simulasi payroll; keputusan produknya di [rancangan](../../superpowers/specs/2026-12-14-cuti-lembur-persetujuan-payroll-design.md).

- Gaji pokok, tunjangan tetap dan tidak tetap, serta golongan per karyawan, berlaku mulai tanggal tertentu.
- Simulasi satu periode (bulan kalender atau cut-off): prorata per hari kerja, potongan cuti tanpa upah, upah lembur, daftar yang belum beres, unduh CSV.
- Belum ada: PPh 21, BPJS, THR, kunci periode, slip gaji, pembayaran, reimbursement, kasbon, EWA.

## Architecture placement

- Backend owner: `src/domains/payroll`, `src/domains/reimbursement`, `src/domains/cash_advance`.
- Frontend owner: `resources/js/domains/payroll`, `resources/js/domains/reimbursement`, `resources/js/domains/cash-advance`.
- Accounting/payroll provider adapter berada di `src/domains/integrations`; payroll domain hanya memakai contract/event.

## Fondasi

- HRMS adalah source of truth variabel HR, bukan mesin payroll/pajak final kecuali scope kontrak menyatakan demikian.
- Cutoff adalah state machine: open, preview, locked, exported, acknowledged, reopened by exception.
- Payroll input memakai immutable snapshot dan lineage; tidak ada perubahan silent setelah lock.

## Masterdata

- Payroll cutoff calendar, salary/effective movement, workday/attendance, leave/overtime variables.
- Reimbursement policy/category/limit, claim, receipt/OCR metadata, approved/payout state.
- Cash advance principal, tenor, installment, deduction, settlement.
- EWA eligibility/consent/provider reference, payslip, tax document, accounting mapping.

## Logika bisnis

1. Readiness checklist menunjukkan missing attendance, pending approval, unlinked employee, and unresolved exception.
2. Prorata dihitung dari effective-dated employment/salary/movement dan rule policy yang dipilih.
3. Reimbursement mengecek plafon, duplicate receipt, eligibility, approval, payout, dan tax treatment.
4. Kasbon membuat installment schedule dan payroll deduction; failed deduction menjadi reconciliation exception.
5. Lock membekukan snapshot; reopen harus permission khusus, reason, compensating audit, dan new version.
6. EWA hanya melalui provider contract, consent, limit, affordability, repayment, dan failure handling.

## Integrasi & pelaporan

- API: `/payroll-sync/{cutoff_period}/lock`, report run, secure payslip/tax document download.
- Export payroll/accounting memakai versioned contract, idempotency, acknowledgement, retry/DLQ, dan reconciliation.
- Events: cutoff locked, export created, export acknowledged, payout failed, deduction reconciled.
- Reports: cutoff readiness, payroll rework, overtime cost, unpaid leave, reimbursement aging/limit, cash advance outstanding, EWA exposure, accounting variance.

## Goals penerapan

- Payroll cut-off tidak lagi bergantung pada gabungan Excel manual.
- Setiap amount dapat ditelusuri ke source event, rule version, approval, dan snapshot.
- Tidak ada data baru masuk lock tanpa exception workflow.
- Finance menerima export yang idempotent dan dapat direkonsiliasi.

## Dokumentasi penggunaan

### HR/Finance

1. Buka cutoff readiness dashboard.
2. Selesaikan exception dan pending approval.
3. Preview variables/prorata, minta four-eyes approval.
4. Lock cutoff, export, tunggu acknowledgement, lalu monitor reconciliation.

### Employee

- Ajukan reimbursement/kasbon, lihat status dan cicilan, unduh payslip/tax document melalui portal SSO.

### Troubleshooting

- Lock ditolak: cek pending approval, missing attendance, prior lock, atau permission.
- Export mismatch: gunakan snapshot/correlation ID dan reconciliation, bukan re-export blind.
- Receipt sensitif: pastikan object reference, classification, expiry, dan access audit.


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [ ] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [ ] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [ ] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [ ] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
