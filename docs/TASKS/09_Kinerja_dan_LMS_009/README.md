# Task 009 — Performance Management dan LMS

**Status:** `PLANNED`  
**Fase:** P3  
**Owner:** HRBP + L&D  
**Dependensi:** 003, 006

## Architecture placement

- Backend owner: `src/domains/performance` dan `src/domains/lms`.
- Frontend owner: `resources/js/domains/performance` dan `resources/js/domains/lms`.
- Calibration/anonymous review/quiz policy adalah domain service; dashboard memakai analytics public contract.

## Fondasi

- Performance cycle, goal, review, calibration, learning assignment, dan certificate semuanya versioned dan scoped.
- Evidence dan feedback memiliki privacy class; 360 anonymity tidak boleh dibuka oleh manager/administrator.
- Hasil performance menjadi approved input untuk bonus/promotion, bukan direct payroll write.

## Masterdata

- Performance cycle, KPI/OKR, weight, metric, calculation method, competency rubric.
- Reviewer relationship, 360 anonymity threshold, feedback, 1-on-1 agenda/action item.
- Calibration committee, potential/performance score, nine-box quadrant.
- Course, module/content, mandatory audience, quiz/question bank, pass score, certificate, expiry/re-certification.

## Logika bisnis

1. Goal weight total 100%; progress memiliki cadence dan reminder.
2. KPI mendukung maximize/minimize/binary dengan formula/test vector.
3. Review memiliki self/manager/peer/subordinate path dan confidentiality threshold.
4. Calibration menghasilkan raw vs calibrated score, reason, committee audit.
5. Mandatory learning memberi due date, retake, escalation, completion evidence, certificate lifecycle.
6. Performance result hanya dapat dikirim ke compensation/payroll setelah cycle approved.

## Integrasi & pelaporan

- Org graph menentukan manager/reviewer; notification dan approval memakai workflow engine.
- Learning content memakai secure object reference; certificate event dapat dipakai onboarding/compliance.
- Reports: goal completion, review completion, score distribution/bias, 360 response, 1-on-1 action aging, nine-box, course completion, quiz score, certificate expiry.
- Manager dashboard hanya menampilkan team scope; HR/L&D report memakai privacy policy.

## Goals penerapan

- Performance review bukan formalitas: goal/check-in/evidence/action item tercatat.
- L&D dapat membuktikan SOP/orientation completion cabang jauh.
- Reviewer confidentiality dan calibration dapat diaudit.
- Bonus/promotion decision memiliki lineage ke approved performance snapshot.

## Dokumentasi penggunaan

### Employee

1. Review goal, update progress/evidence, isi self-assessment.
2. Ikuti course/quiz, cek score, certificate, dan due date.

### Manager

- Review goal/check-in, beri feedback, catat 1-on-1 action, dan selesaikan evaluation dalam SLA.

### HR/L&D

- Buka cycle, assign course, monitor exception, jalankan calibration, publish approved result.

### Troubleshooting

- Score tidak sesuai: cek formula, weight total, evidence, dan cycle version.
- 360 bocor: cek anonymity threshold dan field-level permission.
- Certificate hilang: cek enrollment, pass status, artifact, dan expiry/reissue policy.


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [ ] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [ ] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [ ] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [ ] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
