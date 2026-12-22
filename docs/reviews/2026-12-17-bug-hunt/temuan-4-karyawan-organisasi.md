BUG HUNT: employees, organization, analytics, integrations. Read-only; nothing changed or run, so every finding comes from reading code.
Base: /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS (paths below are relative to it). Result: no kritis, 1 tinggi, 3 sedang, 8 rendah.

TINGGI

1. Import bypasses the `incoming` rules
- Where: src/domains/employees/application/services/import_employees.rs:67-175 (`judge`), :697; rule at src/domains/employees/domain/policies.rs:103-115.
- Scenario: `incoming_problem` is called only in create_employee.rs:30 and update_employee.rs:33. A row with `incoming` can:
  - create a person with a past or empty hire date; with an empty one `employees:start` never activates them;
  - turn a working employee back into incoming (`movement_only` does not catch it, even with a structure), dropping them from headcount, approvals, announcement audiences and other exclusions;
  - blank the hire date of a waiting person.
- The import page (employee-imports/Create.vue:179) promises the date rule.
- Confidence: high (grep for every caller, traced `judge`).
- Fix: in `judge`, call `incoming_problem(existing.get(number), &form.details(), today)` and map AlreadyWorking to a `status` row error, StartDate to `hire_date`.
- Test (employees/tests/import_tests.rs): incoming with a past date, with no date, and over an active employee are all rejected and nothing is saved; re-importing an unchanged incoming row still passes.

SEDANG

2. Renaming a department or position silently orphans announcement audiences and LMS rules
- Where: src/domains/organization/application/services/manage_structure.rs:124-133, :206-215; src/domains/employees/infrastructure/org_people.rs:84.
- Cause: rename touches only `employees` and pending `employment_changes`. Announcements store the department by name (database/tenant/2026_12_14_380000_create_announcements.rs:17; matched at organization/domain/announcement.rs:39). LMS rules store department/position names (2026_12_17_240000_create_lms_courses.rs:77-83; matched at lms/domain/policies.rs:135-137).
- Scenario: rename "Operasional" to "Operations". The published announcement vanishes for all staff (attachment 404), a scheduled draft publishes to nobody, and LMS rules stop enrolling new people. The page says renaming also renames employee data, so nobody expects this.
- Confidence: high for both. Performance goals also store a department name; I did not trace its effect.
- Fix: rename those values in the same transaction (announcement repository method, plus a port for LMS), or store ids.
- Test (organization/tests/structure_tests.rs): publish a department announcement, rename, the employee still sees it; same for an LMS rule.

3. CSV formula injection through `;`
- Where: src/shared/files/spreadsheet.rs:20-24, writer :30 (shared code, used by employee and identity exports).
- Cause: `safe_cell` checks only the first character, and the csv writer does not quote on `;`.
- Scenario: an employee sets their address (self-service contact) to `x;=cmd|' /C calc'!A0;y`. HR opens the CSV in Indonesian-locale Excel, where `;` separates cells (the file itself notes this at :407), and a formula cell appears.
- Confidence: high on the writer; Excel behaviour not run.
- Fix: also neutralise formula starts that follow `;`, tab or newline.
- Test (shared/files tests): `safe_cell("x;=1+1")` yields no segment starting with `=`.

4. Draft signature documents can be discarded outside the user's branches, with no audit
- Where: src/domains/employees/application/services/manage_signatures.rs:187-206; handler employees/delivery/http/handlers.rs:2513.
- Scenario: a branch-limited holder of EMPLOYEES_SENSITIVE (not company-wide) sends DELETE with another branch's draft id. `employees().find` is branch-filtered and returns None, the discard still runs, and the audit entry is skipped because `employee` is None.
- Confidence: high.
- Fix: return 404 when the employee is not found, as `send` effectively does.
- Test (signature_tests.rs): restricted user gets 404 and the draft remains.

RENDAH

5. Retention may purge a re-hired leaver too early (deletion is irreversible)
- Where: employees/infrastructure/org_people.rs:59-64; application/services/purge_former.rs:51.
- Scenario: tenant without a structure; leaves by movement (D1), is re-hired by direct edit, leaves again by direct edit. `left_on` is still D1, so identity numbers and documents are purged counting from D1.
- Confidence: traced, narrow preconditions.
- Fix: ignore an ending change once the person was re-hired after it (record the re-hire or the new leaving date).
- Test (retention_tests.rs): that sequence keeps the data.

6. A future manager cannot be set for an incoming person from the chart, and they show as "Sudah tidak bekerja"
- Where: organization/application/services/report_organization.rs:64, :256-258; resources/js/domains/organization/composables/usePeople.ts:15.
- Scenario: `present()` drops incoming, so the "Usulkan atasan" picker lacks them, and a pending line for one (API or movement) renders as no longer working. The spec (2026-12-16-task-008 design, line 214) says future reporting lines include incoming; line 203 excludes them from reports, so confirm the intent.
- Fix: pass incoming people, labelled "Belum mulai", as subjects and names for the chart only.
- Test (report_tests.rs): an incoming person is selectable as subject.

7. `incoming` treated as employed elsewhere
- Birthday and contract reminders include them (send_reminders.rs:202, :231, :264).
- Deleting a never-started person publishes `employee.terminated` (delete_employee.rs:63-65).
- They can submit profile changes, including bank account (change_profile.rs:36), although Domain_Modular_Architecture.md:353 says they may not apply for anything. This needs a product decision: onboarding may expect them to complete their data.
- "Aktifkan sekarang" (start_incoming.rs:38-55) moves the hire date to today but leaves a future-dated placement change unapplied, so employment type and contract wait until the old date.
- Confidence: high on behaviour, intent open for the profile change.
- Fix: exclude incoming in the first two; apply or re-date the placement change on early start.
- Test: reminder_tests.rs and incoming_tests.rs.

8. Receipt reader destination can change without a new declaration
- Where: integrations/application/services/read_receipt.rs:55-63.
- Scenario: enable with the sandbox (declare), then switch to `http_v1` or another URL with the box unticked. It is accepted, and files go to a provider nobody declared for, while the UI and task README say the declaration is about "that provider".
- Confidence: high. Fix: require `declared` when provider or URL changes while enabled. Test: receipt_tests.rs.

9. Outbound answers are buffered whole before the 256 KiB cut
- Where: integrations/infrastructure/signed_http.rs:91-92 (framework docs http-client.md:70: the body is already buffered).
- Scenario: a tenant-configured endpoint streams gigabytes within the 10 s timeout and exhausts memory on the shared server.
- Confidence: high. Fix: use `.stream()` and stop at `ANSWER_LIMIT`. Test: oversized fake answer is cut without full buffering.

10. Accounting delivery races
- `deliver_due` computes `now` and the 5-minute lease once per run (deliver_events.rs:78-81). After about 30 timeouts, later claims have leases already expired, and the scheduler runs overlapping runs by default, so one try can be sent twice with a stale signature timestamp.
- `accepted` and `give_up` update by id only (postgres_delivery_repository.rs:120, :152). A period reopened during an in-flight try can flip Cancelled back to Failed, so the superseded payroll payload becomes resendable.
- Confidence: traced, narrow (volume is low).
- Fix: take `now` per delivery, add `without_overlapping`, and guard both updates with status = Pending. Test: delivery_tests.rs, cancel between claim and settle stays Cancelled.

11. API list error message omits INCOMING
- Where: employees/delivery/http/handlers.rs:1873 (the export API message does too). `INCOMING` is accepted. Fix the text; test in api_tests.rs.

12. Orphaned files on failure (vault only, no leak)
- A profile change whose transaction errors keeps its evidence file (change_profile.rs, the `?` after the transaction skips the removal).
- A signature report that loses the concurrent race leaves a signed copy (manage_signatures.rs `receive`).
- Fix: remove on error and on the lost race. Test: profile_change_tests.rs, signature_tests.rs.

CHECKED, NO DEFECT FOUND
- Signature webhook: HMAC, 300 s tolerance, constant-time compare, event dedupe.
- Outbound SSRF: address check plus DNS pinning, no redirects.
- Secrets: encrypted, never returned to pages, not flashed.
- Audit entries: fingerprints and ids only in what I read.
- Import, export and invite are company-wide permissions, so branch-limited users cannot use them.

NOT EXAMINED
- Frontend: most employees pages and components (Show.vue, cards, people, reconciliation, reports, signature pages); organization Reports.vue, team page, announcement list template, PollPanel, RouteSteps.
- Migrations: only the few cited.
- Employees offboarding/asset/document/account domain files, mappers, records, encrypted disk adapter.
- Organization structure, reporting, place and time-zone repositories.
- Tests, mostly. No test run and no browser or Excel check.