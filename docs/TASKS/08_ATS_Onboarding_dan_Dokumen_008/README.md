# Task 008 — ATS, Onboarding, dan Dokumen HR

**Status:** `PLANNED`  
**Fase:** P3  
**Owner:** Recruiter + HR + IT/GA  
**Dependensi:** 002, 003, 006

## Architecture placement

- Backend owner: `src/domains/ats`; secure document/e-sign provider memakai `src/shared/files` dan `src/domains/integrations`.
- Frontend owner: `resources/js/domains/ats` dan employee document screens di public contract employees.
- Candidate data tidak boleh masuk ke `employees` repository sebelum conversion service berhasil.

## Fondasi

- Candidate identity, consent, and talent-pool privacy dipisahkan dari employee/SSO identity sampai conversion disetujui.
- Hiring flow memakai requisition approval dan headcount/budget control.
- Hired candidate dikonversi terkontrol ke employee draft; tidak boleh membuat identity global tanpa SSO-AUTH.

## Masterdata

- Job requisition, department/position, headcount, budget, job post/channel.
- Candidate, resume, source, consent, pipeline stage, interview plan/scorecard.
- Offer version, signer, expiry, response/ghosting reason.
- Onboarding checklist: HR, IT, GA, employee, due date, dependency, evidence.
- Document template, merge fields, e-sign provider ID/status, signed artifact/expiry.

## Logika bisnis

1. Requisition harus disetujui sebelum publish.
2. Candidate pipeline menyimpan stage history, evaluator, score, and reason; deduplication mencegah candidate duplicate.
3. Offer memiliki expiry/reminder/e-sign; decline/ghosting dicatat sebagai reason.
4. Hired conversion memetakan field, melakukan duplicate check, membuat employee draft, dan mengirim onboarding task.
5. Contract/letter template memakai versioned merge field, signed webhook, dan secure artifact.

## Integrasi & pelaporan

- Career page/portal adapter, calendar interview, e-sign provider webhook, IT/GA task integration, SSO invitation/app-access setelah employee eligible.
- Reports: time-to-hire, cost/source conversion, pipeline aging/drop-off, offer acceptance, onboarding overdue, equipment/email/access readiness.
- Audit: candidate consent, field access, interviewer score, offer signature, conversion mapping.

## Goals penerapan

- Tidak ada CV tercecer di email personal.
- Hired candidate tidak perlu diinput ulang manual.
- Hari pertama employee memiliki owner dan status untuk email, laptop, badge, dokumen, dan orientation.
- HR dapat menyajikan funnel dan time-to-hire tanpa menggabungkan spreadsheet.

## Dokumentasi penggunaan

### Recruiter

1. Buat requisition, minta approval, publish channel.
2. Masukkan/import candidate, jadwalkan interview, isi scorecard.
3. Kirim offer, pantau signature/expiry.
4. Convert Hired dan review employee draft/onboarding checklist.

### HR/IT/GA

- Kerjakan task sesuai dependency/SLA, upload evidence, dan eskalasi overdue.

### Troubleshooting

- Candidate duplicate: cek email/phone/source history.
- Conversion gagal: cek mapping, duplicate employee, required consent.
- E-sign tidak berubah: cek webhook signature/event ID/retry queue.


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [ ] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [ ] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [ ] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [ ] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
