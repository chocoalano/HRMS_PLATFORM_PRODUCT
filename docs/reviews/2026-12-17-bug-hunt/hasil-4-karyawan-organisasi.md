# Hasil perbaikan batch 4 (karyawan, organisasi, integrasi)

Laporan agen perbaikan; verifikasi ulang dicatat di laporan akhir.

All 12 findings were confirmed and fixed. I also fixed the same gap as finding 8 in the earned-wage settings. No migration was added, so the dev tenant was not touched. No git commands used.

All paths are under `/Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS/`. Test names are in the `tests/` folder of the domain named.

## Per finding

**1 (high) Import bypassed the "incoming" rules.** Confirmed: a file with a past date, no date, or `incoming` over a working employee was accepted.
- Fix: `src/domains/employees/application/services/import_employees.rs:173` now calls `incoming_problem`. The two messages moved to `domain/policies.rs:103`.
- Test: `an_import_keeps_to_the_rules_for_someone_waiting_to_start`.
- The bearer API import uses the same service, so it now rejects these rows too.

**2 Renaming a department or position orphaned names.** Confirmed for announcements, LMS rules and performance cycles. The reviewer had not traced performance.
- Announcements: `organization/.../manage_structure.rs:137` and `postgres_announcement_repository.rs:129`.
- LMS and performance: new `NamedRecords` trait and `NameKeepers` list (`organization/application/ports.rs:33-39`), called in `infrastructure/registered_people.rs:20`, registered in `src/app.rs:43`, implemented in `lms/` and `performance/infrastructure/named_records.rs`.
- Tests: `an_announcement_still_reaches_its_department_after_a_rename`, `rules_follow_a_renamed_department_and_position`, `a_renamed_department_keeps_its_place_in_cycles_still_running`.
- The structure page tour text and the architecture doc now say what a rename reaches.

**3 CSV formula injection after `;`.** Confirmed: `x;=1+1` went out unchanged.
- Fix: `src/shared/files/spreadsheet.rs:25-48` also guards after `;`, tab and newline; `plain()` (:441) removes the guard on import.
- Test: `a_formula_cannot_start_a_cell_after_a_separator_and_reads_back_as_typed`.
- This applies to every export using `safe_cell`. One old expectation changed: `"\t=cmd"` now exports as `'\t'=cmd`.

**4 Draft signature document discarded outside one's branches.** Confirmed: 303 and the draft was gone.
- Fix: `manage_signatures.rs:193-195` returns 404.
- Test: `a_draft_of_someone_outside_ones_branches_cannot_be_thrown_away`.

**5 Retention could purge a re-hired leaver early.** Confirmed: identity numbers and documents were purged.
- My first repro passed wrongly (my test let the session expire). I corrected it and checked that it fails with the fix switched off.
- Fix: `employees/infrastructure/org_people.rs:54-65` and `:129` ignore an old leaving once history shows a later return.
- Test: `someone_taken_on_again_is_not_purged_by_their_old_leaving`.

**6 Chart could not set a manager for an incoming person.** Confirmed: no `joining` data, and a pending line read "Sudah tidak bekerja".
- Fix: `report_organization.rs:68`, chart handler `handlers.rs:482`, `Chart.vue:38,68`. They appear as "(Belum mulai)" subjects and names only, not on the tree, not as managers or delegates.
- Tests: `the_chart_names_who_is_still_to_start_so_a_manager_can_be_set`, plus a case in `pages.test.ts`.

**7 "incoming" treated as employed.** Confirmed for three of the four points.
- Reminders: no birthday or contract reminders (`send_reminders.rs:204`), also dropped from the "contracts ending" list (`report_attention.rs:73`). Document-expiry reminders still go.
- Delete: publishes `updated.v1` with `deleted` instead of `terminated.v1` (`delete_employee.rs:66`).
- Early start: the waiting first agreement moves to today and is applied if approved (`start_incoming.rs:63,96,110`; new `redate` at `postgres_employment_repository.rs:144`).
- Tests: `someone_still_to_start_gets_no_birthday_or_contract_reminder`, `deleting_someone_who_never_started_tells_nobody_they_were_terminated`, `starting_early_brings_the_first_agreement_along`.
- Profile changes, including bank details: **not changed** (product decision).

**8 Receipt reader destination changed without a new declaration.** Confirmed.
- Fix: `read_receipt.rs:56`; the same in `earned_wage/.../manage_policy.rs:78`. Tour text updated on both pages.
- Tests: `sending_receipts_somewhere_else_needs_the_declaration_again`, `another_provider_needs_the_declaration_again`.

**9 Outbound answers buffered whole.** Confirmed: all 64 MiB offered was read.
- Fix: `integrations/infrastructure/signed_http.rs:76-110` streams, stops at 256 KiB, and keeps a 10 s total deadline.
- Tests: `an_endless_answer_is_read_no_further_than_what_is_kept`, and `an_answer_that_trickles_is_given_up_on_in_time` (a guard written with the fix, not run before it).

**10 Delivery races.** Confirmed: both tries were signed with the same time, and a cancelled delivery flipped back to Failed.
- Fix: time taken per try (`deliver_events.rs:82`), `without_overlapping_for(10 min)` (`jobs.rs:19`), claim, retry and give-up only while Pending (`postgres_delivery_repository.rs:104-162`).
- Tests: `each_try_is_timed_and_signed_at_the_moment_it_is_made`, `a_delivery_called_off_during_its_try_stays_called_off`.
- The overlap lock itself has no test.

**11 API error omitted INCOMING.** Confirmed.
- Fix: `employees/delivery/http/handlers.rs:1870,2257`, and the three enums in `openapi_hrms_core.yaml`.
- Test: `the_refusal_of_an_unknown_status_names_every_status`.

**12 Orphaned files.** Confirmed for profile evidence and the signed copy; a sibling in document upload had it too.
- Fix: `take_back` (`manage_documents.rs:74`), used at `:67`, `change_profile.rs:102` and `manage_signatures.rs:277`. A file is kept if only the commit failed, since the row may have been saved.
- Tests: `the_paper_of_a_request_that_failed_is_not_left_behind`, `a_report_that_loses_the_race_leaves_no_copy_behind`, `a_paper_that_could_not_be_written_down_is_not_left_on_the_disk`.

## Choices made, for the user to check
- **Re-hired then left again by direct edit (5):** the leaving date is treated as unknown. Nothing is purged and payroll flags "left without date". HR can record the leaving as an employment change with the real date (from reading the code, not tested).
- **Late acceptance (10):** if the receiver accepts a delivery that was cancelled mid-try, it is still recorded as Accepted, because accounting does have it. This differs from the reviewer's "guard both updates". It cannot be resent, and payroll ignores the superseded version.
- **Declaration (8):** needed when switching on, or changing to another outside service or address. Switching to the sandbox needs none, since nothing leaves.
- **Renames (2):** published and closed performance cycles keep the old names. If a course already has a rule for the new name, the old rule is left alone.
- **Early start (7):** a salary dated on the planned start is not moved, so payroll may flag that person as partly without salary.

## Left open
- **Product decision:** may an incoming person request profile changes, including bank details? The architecture doc says they may not apply for anything.
- Departments or positions renamed before this fix stay orphaned; nothing repairs old data.
- Branch renames happen on the platform with no HRMS hook, so LMS rules and performance scopes naming a branch can still be orphaned.
- ATS requisition titles are free text and were left as they are.
- I did not check other domains (ATS, performance, attendance, leave, reimbursement) for the orphaned-file pattern.

## Mobile and SSO
I found no consumer in `../MOBILE-APPS` or `../SSO-AUTH` of the changed error text or employee events (searched by name). Nothing changed there.

## Tests and gates
- Before fixes: `cargo test --lib -- <20 names in W/f4-tests.txt>` gave 19 failures and 1 pass (finding 5, explained above). The chart vitest case also failed.
- `cargo test --lib -- domains::employees:: domains::organization:: domains::integrations:: domains::lms:: domains::performance:: domains::earned_wage:: domains::ats:: domains::payroll:: testing:: shared::` gave 1075 pass, 1 fail (the old expectation in finding 3, since updated).
- Rerun after that: export and import tests 67/67; after a lint fix in the delivery tests, `domains::integrations::` 43/43.
- Frontend: `vitest related` 32/32; architecture and tour 113/113.
- `cargo clippy --all-targets`, `cargo fmt --check`, `npm run types:check`, `npm run check` and `npm run build` are clean.

## Cleanup
- Database names equal `db_baseline.txt`.
- Roles equal `role_baseline.txt` except the known `..._aitools` role from another project.
- `storage/app/private/tenants/6f1c2a52-*` removed; only the dev tenant's folder remains.

Logs and progress are in `/Users/ict/.claude/projects/-Users-ict-Documents-MyProjects-LARARUST-ERP-PLATFORM/a1150e80-789a-435b-82bc-c8efb5197d14/work/` (`f4-*.log`, `fix4-PROGRESS.md`).
