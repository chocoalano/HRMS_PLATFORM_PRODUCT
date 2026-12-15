# Discovery Requirements Traceability — 100 Pertanyaan Klien

Status: **canonical target design**  
Tanggal: 2026-12-13  
Pemilik: HR Product, Senior HR Consultant, Client Implementation Lead

Dokumen ini memastikan setiap pertanyaan discovery memiliki jawaban desain yang dapat diturunkan menjadi kebijakan, workflow, data, kontrol akses, laporan, dan acceptance criteria. Pertanyaan discovery tidak boleh dijawab dengan asumsi global: nilai jawabannya menjadi konfigurasi tenant/company yang memiliki owner, effective date, bukti kebijakan, dan versi.

## 1. Guardrail terhadap core SSO-AUTH

1. **Identity**: HRMS menerima identitas dari SSO-AUTH melalui `sso-sas`; `sub` adalah kunci identitas, bukan email atau password lokal.
2. **Tenant**: tenant canonical adalah `Tenant.public_id` UUID dari SSO-AUTH. HRMS tidak membuat tenant, tidak membuat user login, dan tidak menjadi sumber kebenaran membership.
3. **Company dan branch**: SSO-AUTH belum membuka ID publik atau API untuk company/branch (lihat PRD §4.1). Bila sudah tersedia di platform core, HRMS mereferensikan `company_id`/`branch_id` milik platform. HRMS tidak membuat root `companies` kedua yang bertentangan dengan registry platform.
4. **Storage**: data domain HRMS berada pada tenant database/schema `hrms`; referensi ke identity, tenant, company, dan branch eksternal disimpan sebagai opaque ID dan divalidasi melalui boundary service/API, bukan cross-domain foreign key.
5. **Authorization**: SSO app access menentukan siapa boleh masuk HRMS. Permission operasional seperti `employees.update`, `attendance.approve`, dan `payroll.lock` tetap dikelola HRMS. `app_role` SSO bukan pengganti RBAC HRMS.
6. **API**: access token SSO bersifat opaque; API HRMS (target) memvalidasinya lewat userinfo SSO-AUTH (`aud` harus client HRMS), lalu memeriksa tenant claim dan permission. RS256/issuer hanya berlaku untuk ID token dan security event token. Tenant/company context diturunkan server dari token dan membership; client tidak boleh menentukan scope akses dengan field request.
7. **Integration**: perubahan lintas aplikasi memakai versioned event, `idempotency_key`, `correlation_id`, outbox/inbox, retry, dan dead-letter handling. Tidak ada direct write ke database SSO-AUTH.
8. **Privacy dan audit**: data sensitif memiliki classification, masking, export approval, retention, dan append-only audit trail. Penghapusan atau koreksi dilakukan sebagai compensating record.

## 2. Format jawaban discovery

Setiap sesi implementasi menghasilkan record berikut untuk Q1–Q100:

| Field | Isi wajib |
|---|---|
| `question_id` | Q1 sampai Q100 |
| `answer` | jawaban klien, bukan asumsi vendor |
| `policy_owner` | HR, Finance, Operations, IT, atau Management |
| `scope` | tenant, company, branch, site, department, atau employee |
| `effective_from` / `effective_to` | periode berlaku kebijakan |
| `evidence` | SOP, regulasi, contoh file, kontrak, atau keputusan rapat |
| `requirement_ids` | requirement yang dipicu |
| `acceptance_metric` | ukuran keberhasilan dan target |
| `phase` | P0 foundation, P1 core, P2 operations, P3 advanced |

Status coverage: **C** = covered oleh target design, **D** = membutuhkan keputusan discovery klien, **I** = belum tersedia pada implementasi HRMS saat ini.

`question_id` juga menjadi traceability ID stabil: Q1 dipakai sebagai parent requirement untuk acceptance criteria, backlog item, test scenario, migration mapping, dan sign-off. Satu Q boleh menghasilkan beberapa child requirement, tetapi tidak boleh hilang dari traceability matrix.

## 3. Matriks traceability Q1–Q100

### A. Core HR, administrasi, dan kepatuhan dokumen

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q1 | Dokumen apa yang hilang dan paling lama dicari | `employee_documents`, document type, classification, full-text metadata, retention; audit pencarian dan hasil temu dokumen | C/D |
| Q2 | Waktu membuat surat rutin | versioned `document_templates`, merge fields, approval, e-sign, SLA waktu dari draft sampai signed | C/D |
| Q3 | Kontrak PKWT terlewat | contract start/end, legal status, reminder 90/60/30/7 hari, escalation, renewal decision log | C/D |
| Q4 | Perubahan status di tengah bulan | effective-dated employment history, promotion/transfer/salary change, immutable timeline, payroll impact flag | C |
| Q5 | Perbedaan data HR, Finance, dan cabang | master-data ownership, validation rules, reconciliation report, conflict queue, source-of-truth per field | C/D |
| Q6 | Serah terima aset saat masuk/resign | `company_assets`, assignment, condition, handover/return checklist, outstanding asset report | C |
| Q7 | Tanda tangan basah direksi/cabang | e-sign provider adapter, signer routing, webhook status, fallback exception and SLA | C/D |
| Q8 | Risiko NIK, NPWP, dan gaji bocor | field classification, encryption/masking, least privilege, export approval, access and download audit | C |
| Q9 | Pertanyaan administratif berulang | ESS profile, contract/document portal, BPJS fields, self-service and searchable FAQ | C |
| Q10 | Reminder paling bernilai | configurable reminder catalog, priority, channel, owner, escalation, delivery/read status | C/D |
| Q11 | Struktur organisasi dan matrix reporting | effective-dated org units, primary/secondary manager, approval graph, cycle prevention | C/D |
| Q12 | Kecepatan data baru masuk approval | event-driven org sync, approval graph rebuild, effective date, acceptance: new employee/mutasi visible within agreed SLA | C |

### B. Kehadiran, GPS, dan shift kompleks

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q13 | Titip absen, fake GPS, manipulasi foto | device/session binding, geofence, selfie liveness/provider result, anomaly score, review queue; client signal bukan bukti tunggal | C/D |
| Q14 | Log mesin fingerprint offline/beragam | adapter per device, `raw_punches`, idempotent import, timezone/device mapping, reconciliation and retry | C |
| Q15 | Validasi pekerja lapangan berpindah lokasi | multi-site assignment, visit/punch evidence, route/site policy, offline capture and later sync | C/D |
| Q16 | Shift malam, split shift, perubahan mendadak | shift template, cross-midnight interval, split segments, roster version, override approval | C |
| Q17 | Rekap telat, pulang cepat, lupa clock-out | attendance engine, missing-punch workflow, monthly exception queue, auto calculation and HR override audit | C |
| Q18 | Tukar shift melalui WhatsApp | shift swap request, eligibility, mutual confirmation, manager approval, roster lock/version | C |
| Q19 | Sinyal hilang menyebabkan absent | offline signed event, device timestamp/server receipt, conflict resolution, grace period policy | C/D |
| Q20 | Toleransi berbeda antar jabatan/cabang | policy scoped by company/branch/role/shift, priority resolution, effective dating, policy simulator | C/D |
| Q21 | Kalender roster 50+ orang | manager roster board, bulk assign/copy, conflict indicators, mobile responsive and permission-limited view | C |
| Q22 | Notifikasi belum clock-in | scheduled rule engine, tolerance window, escalation to supervisor/HR, delivery retry and suppression | C |
| Q23 | Koreksi absensi dari HP | attendance correction with evidence, delegated approval, one-tap action, audit and SLA aging | C |
| Q24 | Absen di beberapa geofence | site policy with allowed locations, per-shift radius, temporary assignment, fraud/anomaly logging | C/D |

### C. Cuti, izin, dan saldo kuota

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q25 | Kesalahan saldo cuti | ledger-based balance, transaction types, recalculation, adjustment reason, before/after audit | C |
| Q26 | Masa tunggu dan carry-over | leave policy version, eligibility rule, accrual schedule, expiry/carry-over cap | C/D |
| Q27 | Perubahan cuti bersama pemerintah | holiday calendar import, bulk policy transaction, preview/dry-run, approval and rollback compensation | C |
| Q28 | Paid, special, unpaid leave | leave type classification, payroll mapping, entitlement, required evidence, approval policy | C |
| Q29 | Bentrok cuti satu tim | team calendar, staffing threshold, overlap warning, manager override with reason | C |
| Q30 | Validasi surat dokter | attachment required by leave type, file validation, reviewer queue, privacy classification | C |
| Q31 | Half-day dan izin beberapa jam | duration unit day/half-day/hour, timezone, overlap and attendance/payroll conversion | C |
| Q32 | Salah memilih jenis cuti | localized labels, plain-language descriptions, eligibility filter, preview of balance/payroll effect | C |
| Q33 | Sisa cuti saat resign | exit policy decision: encash/forfeit, final payroll event, approval and statutory exception | C/D |
| Q34 | Tampilan saldo mobile | balance card, accrual/expiry explanation, transaction history, accessible language and offline-safe read | C |

### D. Lembur dan regulasi ketenagakerjaan

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q35 | Akurasi rumus PP 35/2021 | versioned overtime rule, legal source, calculation test vectors, effective dates, independent recalculation | C/D |
| Q36 | Lembur tanpa persetujuan | pre-approval policy, emergency exception, budget check, reason and escalation | C |
| Q37 | Verifikasi benar bekerja | reconcile approved interval with clock events/roster, evidence state, exception review | C |
| Q38 | Hari kerja/libur/nasional berbeda | calendar-aware multiplier policy by day type and employment class | C |
| Q39 | Manager menghitung manual | auto duration/multiplier/amount preview, approval diff, mobile approve/reject | C |
| Q40 | Jabatan tanpa upah lembur | eligibility policy and substitute time-off-in-lieu mapping | C/D |
| Q41 | Approval cepat tetapi terkendali | multi-level workflow, budget reservation, delegation, SLA/escalation, lock before payroll | C |
| Q42 | Analitik pemborosan lembur | dashboard by company/branch/department/manager, cost, hours, approval lead time, anomaly | C |

### E. Payroll bridge, reimbursement, dan kasbon

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q43 | Lama menyiapkan payroll cut-off | cut-off calendar, readiness checklist, completeness dashboard, owner/SLA per exception | C |
| Q44 | Human error dan revisi slip | source lineage, validation, four-eyes approval, snapshot, lock, correction run with version | C |
| Q45 | Prorata masuk/resign/mutasi | effective-dated salary/employment, payroll calendar, configurable proration rule, testable calculation | C/D |
| Q46 | Reimbursement lama/struk hilang | claim lifecycle, receipt upload/OCR metadata, SLA, duplicate detection, payout status | C |
| Q47 | Plafon klaim per level | policy by role/company/claim type, real-time remaining limit, exception approval | C/D |
| Q48 | Kasbon terpisah dari payroll | cash advance ledger, installment schedule, payroll deduction export, reconciliation | C |
| Q49 | Kasbon tengah bulan/EWA | eligibility, limit, affordability, provider integration, consent, repayment and failure handling | C/D |
| Q50 | Distribusi slip dan 1721-A1 | secure document portal, per-employee authorization, publish notification, download audit and expiry | C |
| Q51 | Jurnal biaya ke accounting | versioned payroll export, chart-of-account mapping, idempotency, acknowledgement/reconciliation | C |
| Q52 | Cut-off lock | state machine open/preview/locked/exported/reopened, role separation, exception approval and audit | C |

### F. Approval, mobile, dan ESS

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q53 | Pengajuan mandek di manager | approval inbox, aging/SLA, notification retry, escalation and bottleneck dashboard | C |
| Q54 | Atasan cuti/dinas/sakit | delegation/substitution with date range, conflict check, audit, no silent reassignment | C |
| Q55 | Approve dari HP | mobile-safe approval summary, one-tap approve/reject, mandatory reject reason, secure session | C |
| Q56 | UI berat/membingungkan/force close | performance budget, mobile-first task flows, accessibility, error telemetry, usability testing | C/D |
| Q57 | Ubah rekening/alamat/PTKP | self-service change request, field risk tier, evidence, maker-checker and effective date | C |
| Q58 | Pengumuman tidak terbaca | announcement targeting, publish schedule, multi-channel delivery and acknowledgement | C |
| Q59 | Bukti baca memo | read receipt with timestamp/version, reminder, exception report; not proof of comprehension | C |
| Q60 | Literasi digital rendah | simplified role-based UI, guided flow, localization, kiosk/helpdesk fallback and adoption metrics | C/D |
| Q61 | Lupa password dan SSO | no HRMS password reset; SSO-AUTH owns identity/recovery and HRMS consumes app access | C |
| Q62 | Tiga quick actions harian | discovery-configured home cards, role/persona analytics, safe defaults: attendance, leave, payslip/profile | C/D |

### G. ATS dan onboarding

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q63 | Tahap rekrutmen paling lambat | funnel stage timestamps, SLA, owner, drop-off reason and bottleneck dashboard | C |
| Q64 | CV tercecer di email | candidate profile, source ingestion, deduplication, consent, searchable talent pool | C |
| Q65 | Koordinasi interview | interview plan, calendar integration, scorecard, interviewer permission and consolidated decision | C |
| Q66 | Input ulang kandidat hired | controlled conversion candidate-to-employee, field mapping, duplicate check, audit and consent | C |
| Q67 | Laptop/email/akses belum siap | onboarding checklist with IT/GA tasks, dependencies, due dates, escalation and completion evidence | C |
| Q68 | Pantau minggu/bulan pertama | onboarding milestones, task owner, employee/manager check-in, overdue dashboard | C |
| Q69 | Career page tanpa IT | configurable published requisition, approval, versioning, anti-spam and source tracking | C |
| Q70 | Metrik rekrutmen sulit disajikan | time-to-hire, cost-per-hire, source conversion, funnel definitions and exportable dashboard | C |
| Q71 | Candidate ghosting saat offering | offer template/e-sign, reminder cadence, expiry, response status and reason capture | C |
| Q72 | Manpower requisition manual | requisition workflow, budget/headcount validation, approval graph, hiring plan linkage | C |

### H. Kinerja dan LMS

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q73 | Performance review dianggap formalitas | continuous cycle, check-in, evidence, calibration, completion/adoption metric | C/D |
| Q74 | KPI terlupakan | goal versioning, progress cadence, reminder, exception dashboard and manager accountability | C |
| Q75 | Penilaian subjektif | rubric, evidence, calibration, bias review, protected feedback and audit | C |
| Q76 | 360 anonim | reviewer selection, anonymity threshold, aggregation, confidentiality and anti-retaliation controls | C/D |
| Q77 | 1-on-1 tidak terdokumentasi | recurring meeting, private notes, action items, due dates, visibility policy | C |
| Q78 | High potential/low performer | talent taxonomy, nine-box inputs, calibration workflow, restricted access and explainable criteria | C/D |
| Q79 | SOP cabang tidak dipelajari | mandatory learning assignment, audience targeting, completion/assessment, escalation | C |
| Q80 | Soal dan sertifikat manual | question bank, randomized quiz, pass rule, certificate template, expiry and re-certification | C |
| Q81 | Manager melihat progres tim | scoped learning dashboard, result visibility policy, privacy-safe drill-down | C |
| Q82 | Kinerja ke bonus/kenaikan | approved performance snapshot event, compensation decision input, lineage and override reason | C/D |

### I. Analytics, reporting, dan keamanan akses

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q83 | Laporan mendadak direksi | executive metric catalog, certified datasets, dashboard, scheduled/exportable report and freshness timestamp | C |
| Q84 | Penyebab turnover | termination reason taxonomy, cohort/tenure analysis, branch/department segmentation and privacy threshold | C |
| Q85 | Gabung banyak Excel | governed semantic model, reconciled source lineage, report builder, import validation | C |
| Q86 | Lacak perubahan data | append-only audit event: actor `sub`, tenant, object, before/after hash/value policy, timestamp, correlation ID | C |
| Q87 | HR Cabang A hanya lihat cabang A | scope-aware RBAC: tenant/company/branch/department, deny-by-default query scope and test matrix | C |
| Q88 | Custom report builder | allowlisted fields, saved report version, row/field security, export approval and expiry | C |
| Q89 | Dashboard visual vs tabel | persona-specific dashboard plus drill-down table, metric definitions and accessibility fallback | C/D |
| Q90 | Backup dan staf resign download DB | encrypted backup, restore test, export DLP, session revocation via SSO, download watermark and alert | C |
| Q91 | Batasi ekspor NIK/gaji | sensitive-field permission, purpose/approval, masked default, alert to authorized security owner | C |

### J. Implementasi, migrasi, dan adopsi

| ID | Kebutuhan yang harus dijawab desain | Data/alur/acceptance utama | Status |
|---|---|---|---|
| Q92 | Alasan sistem lama gagal diadopsi | change-readiness assessment, persona pain points, usability baseline, adoption risk register | C/D |
| Q93 | Kebersihan data Excel | profiling, duplicate detection, field completeness, mapping, quarantine, sign-off and rollback snapshot | C |
| Q94 | PIC HR/IT/Finance | implementation RACI, decision rights, escalation path, tenant/company owner record | C/D |
| Q95 | ERP, mesin absensi, aplikasi lain | integration catalog, adapter/API/webhook, ownership, contract/version, retry/DLQ and reconciliation | C |
| Q96 | Strategi training | role/site-based curriculum, train-the-trainer, sandbox, attendance, assessment and hypercare | C/D |
| Q97 | Target go-live | cutover plan linked to payroll cut-off, freeze window, migration rehearsal, rollback and go/no-go criteria | C/D |
| Q98 | SLA support saat absensi pagi | severity matrix, support hours, incident channel, response/restore SLA, status page and escalation | C/D |
| Q99 | Fitur wajib hari pertama | MoSCoW release gate, critical path: SSO, employee master, attendance, leave, approval, audit, support | C/D |
| Q100 | Definisi sukses setelah 3 bulan | baseline vs target: admin hours, self-service rate, approval lead time, data error, payroll rework, adoption, unresolved tickets | C/D |

## 4. Requirement dan data model minimum

Untuk benar-benar menjawab matriks di atas, desain canonical harus memiliki capability berikut. Nama tabel adalah logical names; physical implementation mengikuti tenant migration dan tidak boleh menghidupkan kembali model `companies` sebagai tenant kedua.

### Core dan policy

- `employees`, `employments`, `employee_identifiers`, `employee_documents`, `document_templates`, `contracts`, `employee_movements`.
- `org_units`, `positions`, `employee_manager_edges`, `sites`, `company_asset_assignments`.
- `policy_versions`, `policy_scopes`, `effective_dates`, `holiday_calendars`, `leave_types`, `attendance_rules`, `overtime_rules`.

### Operations dan approvals

- `shifts`, `rosters`, `raw_punches`, `attendance_events`, `attendance_exceptions`, `attendance_corrections`.
- `leave_ledgers`, `leave_requests`, `overtime_requests`, `shift_swap_requests`.
- `approval_workflows`, `approval_steps`, `approval_delegations`, `approval_actions`, `notifications`, `read_receipts`.

### Payroll dan ESS

- `payroll_cutoff_periods`, `payroll_input_snapshots`, `payroll_exports`, `reimbursements`, `cash_advances`, `cash_advance_installments`, `payslips`, `tax_documents`.

### Talent dan analytics

- `job_requisitions`, `candidates`, `interviews`, `offers`, `onboarding_tasks`.
- `performance_cycles`, `goals`, `reviews`, `one_on_one_meetings`, `calibrations`.
- `courses`, `course_modules`, `quizzes`, `quiz_attempts`, `certificates`, `learning_enrollments`.
- certified metric definitions, report definitions, report runs, export grants.

### Governance dan integration

- `change_requests`, `audit_events`, `data_access_events`, `integration_connections`, `inbox_events`, `outbox_events`, `dead_letter_events`, `webhook_deliveries`, `migration_runs`, `support_incidents`.

Semua domain record wajib memiliki tenant context dari runtime. `company_id`, `branch_id`, dan `site_id` hanya digunakan bila entity tersebut memang terdaftar pada platform/core atau telah diputuskan menjadi HRMS-owned domain dengan boundary yang eksplisit.

## 5. API dan workflow acceptance minimum

API target harus dipublikasikan sebagai `/v1/hrms` atau versi yang disepakati bersama SSO-AUTH—bukan memiliki versi yang ambigu antara `/v2` pada OpenAPI saat ini dan `/v1/hrms` pada platform contract. Setiap command mutating minimal memiliki:

- authenticated SSO subject dan server-derived tenant/company scope;
- permission code dan policy decision;
- `Idempotency-Key` untuk command yang dapat diulang;
- `X-Correlation-ID` dan `causation_id`;
- structured error (`code`, `message`, `fields`, `correlation_id`);
- audit event dan outbox event bila berdampak lintas service;
- asynchronous status untuk import, payroll export, document signing, dan integration delivery.

Acceptance lintas modul:

1. Tenant A tidak dapat membaca, mengubah, atau mengekspor data tenant B walaupun ID diketahui.
2. Branch-scoped user tidak dapat mengakses branch lain melalui manipulasi URL, filter, export, atau background job.
3. Semua policy yang berubah di tengah periode menggunakan effective date dan tidak mengubah histori secara diam-diam.
4. Approval yang sudah digunakan untuk payroll atau dokumen hukum tidak dihapus; koreksi dibuat sebagai compensating event.
5. Semua job eksternal idempotent, dapat di-retry, dan memiliki DLQ/reconciliation.
6. SSO account suspension, deletion, app-access revocation, dan tenant disable mengakhiri akses HRMS sesuai event/TTL yang telah disepakati.

## 6. Prioritas implementasi

### P0 — sebelum desain dianggap konsisten

- Tetapkan tenant/company/branch ownership dengan SSO-AUTH.
- Tandai schema enterprise saat ini sebagai target atau rewrite ke tenant migration.
- Selaraskan OpenAPI dengan OIDC claims, tenant context, idempotency, dan event contract.
- Rancang token bridge server-side untuk employee app access.
- Tetapkan append-only audit enforcement.
- Arsipkan spec database lama yang menyatakan HRMS provisioner.

### P1 — fondasi operasional

- Employee master, documents, contracts, organization, effective-dated history.
- Attendance, roster, leave, overtime, approval delegation.
- Payroll cutoff/export, reimbursement, cash advance, payslip portal.
- Scope-aware RBAC, sensitive export control, audit, notifications.

### P2 — talent dan automation

- ATS/onboarding, performance, LMS, custom report builder, integration adapters.

### P3 — optimasi dan ekosistem

- EWA, advanced anomaly detection, executive analytics, offline/mobile hardening, provider-specific automation.

## 7. Gap implementasi saat ini

Bagian ini sengaja dipisahkan dari target design. Matriks di atas membuktikan bahwa rancangan dapat menjawab seluruh pertanyaan discovery; daftar berikut mencegah pembaca menganggap capability target sudah tersedia di runtime HRMS:

- Runtime saat ini masih berfokus pada SSO session, workspace/tenant selection, employee master, employee account linking, import/export, profile, dan permission dasar.
- Endpoint REST pada OpenAPI, attendance engine, leave ledger, overtime engine, payroll cutoff/export, ATS, performance, LMS, report builder, dan webhook ecosystem belum menjadi implementasi lengkap.
- Employee app-access invite/revoke tersedia di HRMS (PRD §4.6); status tidak mengikuti perubahan akses yang dibuat langsung di console SSO, dan risiko sisa token pelaku tercatat di PRD.
- DDL enterprise belum menjadi tenant migration yang kompatibel dengan provisioning SSO-AUTH; entity ownership dan physical schema harus diselesaikan pada P0.
- Audit immutable, export DLP, offline attendance, load test, restore/failover test, dan production monitoring masih merupakan acceptance work, bukan asumsi selesai.

Karena itu, status `C` pada matriks berarti **covered by design**, bukan “sudah implemented”. Status `D` berarti discovery decision wajib diisi klien sebelum konfigurasi atau build dikunci. Status `I` dipakai pada backlog implementasi ketika capability target sudah disetujui tetapi belum tersedia di runtime.

## 8. Go-live gate berbasis 100 pertanyaan

Desain dan implementasi baru boleh disebut siap discovery sign-off jika:

- Q1–Q100 memiliki record jawaban, owner, evidence, scope, effective date, requirement ID, dan acceptance metric;
- tidak ada pertanyaan berstatus “covered” yang hanya bergantung pada spreadsheet manual tanpa owner dan reconciliation;
- policy yang belum diputuskan tetap berstatus `D`, bukan diam-diam diberi default global;
- setiap capability yang dipilih untuk go-live memiliki API/UI/workflow, permission, audit event, migration mapping, support runbook, dan test scenario;
- hasil pilot mengukur pengurangan pekerjaan administratif, bukan hanya jumlah data yang berhasil diimpor.

