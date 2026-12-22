# Hasil perbaikan batch 3 (ATS, onboarding, persetujuan)

Laporan agen perbaikan; verifikasi ulang dicatat di laporan akhir.

All 12 ATS and approvals findings were confirmed and fixed. None turned out to be wrong or intended. All paths below are under /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS. `ats/` means src/domains/ats/, and `services/` means ats/application/services/.

Proof before the fix: 15 new Rust tests all failed for the stated reason (0 passed, 15 failed), and passed afterwards (15/15). The 2 frontend phone tests also failed first. The one caveat is the frontend test for the finding 8 screen, which was written after the change and never run against the old screen.

PER FINDING (tests are in ats/tests/ unless stated)

1 (high) Merge dropped a waiting erasure or withdrawal request. Before: the merge was accepted.
- A merge is now refused while either record has a waiting request (services/manage_candidates.rs:626). Past requests move to the record that is kept (:649, plus `move_requests` in domain/repositories.rs and postgres_retention_repository.rs). Message in handlers.rs:207.
- Test: retention_flow_tests `records_with_a_waiting_request_are_not_merged_and_what_was_asked_goes_with_the_record_kept`.

2 Converting without an accepted offer left the offer live. Before: offers stayed [Sent, PendingApproval].
- Conversion now withdraws the unanswered offers and retracts their approval (services/manage_offers.rs:878, services/convert_candidate.rs:279). An accepted offer stays.
- `respond` refuses once the person is hired (manage_offers.rs:749), and the answer button is no longer offered.
- Test: conversion_flow_tests `converting_without_an_accepted_offer_takes_the_waiting_one_back`.

3 Rejection or withdrawal left future interviews scheduled.
- Interviews are now called off in the shared `end()` (services/manage_pipeline.rs:369), in move to Rejected (:594) and in withdraw (:680). That also covers the other applications a hire ends, which had the same defect.
- Tests: pipeline_flow_tests `an_application_that_is_rejected_or_withdrawn_calls_off_the_interviews_to_come`, conversion_flow_tests `the_other_applications_a_hire_ends_lose_their_interviews_too`.

4 Foreign phone numbers starting with 8 were rewritten to 628...
- The edit form and the conversion form now keep the `+` (resources/js/domains/ats/schemas/candidate.ts:14, schemas/onboarding.ts:72).
- The same defect on the server is fixed: matching against employees and the contacts written at conversion (convert_candidate.rs:82).
- Tests: candidates.test.ts `sends a kept foreign number back as the foreign number it is`, onboarding.test.ts `starts the record with a foreign number still read as foreign`, conversion_flow_tests `a_foreign_number_finds_the_employee_who_has_it`.

5 Tasks of new hires who had left stayed late forever.
- They are now hidden from "my tasks" (services/manage_onboarding.rs:451-459) and from the recruitment report (services/report_recruitment.rs:197). The false comment on `board` is corrected.
- Test: onboarding_flow_tests `nothing_is_left_to_do_for_a_new_employee_who_has_left`.

6 "Terlambat" notices were never marked read.
- Completing or reassigning a task now settles every notice under the task's key (manage_onboarding.rs:540, :642).
- Test: onboarding_flow_tests `a_late_notice_is_read_once_the_task_is_done`.

7 A reassigned task often told the new owner nothing.
- Each assignment now sends its own notice (manage_onboarding.rs:200). Reassigning resets `reminded_on` and `escalated_on`, and the reminder keys include the date.
- Test: onboarding_flow_tests `whoever_is_given_a_task_is_told_and_chased_even_if_told_before`.

8 The conversion page showed employee records without `employees.view`, and a typed NIK worked as a probe.
- Without the permission, the page now gets no matches, only `on_record` = "working" or "former" (handlers.rs:1760-1779). A typed NIK is ignored without `employees.sensitive` (convert_candidate.rs:373).
- Conversion.vue shows a matching card with the former-employee checkbox, and the page tour text follows.
- Tests: conversion_flow_tests `who_is_on_record_is_for_those_who_may_see_employee_records`, `a_typed_identity_number_tells_nothing_to_someone_without_the_right`; onboarding.test.ts `says only that they are on record to whoever may not see employee records`.

9 Two completions at once both wrote (2 audit entries, expected 1).
- Completion and assignment are now conditional updates on the task still being open (ats/infrastructure/postgres_onboarding_repository.rs:31, :285, :296).
- Test: onboarding_flow_tests `two_completions_at_once_finish_the_task_once`.

10 Scorecards were accepted after the candidate's data was removed.
- An erased record now gives 404. A cleared hired record is refused (services/manage_interviews.rs:632). Scorecard reminders skip cleared records (:535).
- Tests: retention_flow_tests `nothing_is_scored_once_the_data_is_gone`, `nothing_is_scored_once_a_hired_record_was_cleared`.

11 The candidate page and list could disagree on consent.
- The page now uses the consent with the latest expiry (ats/delivery/http/responses.rs:227).
- Test: candidate_flow_tests `the_page_and_the_list_agree_on_whether_a_consent_still_holds`.

12 The person who submitted an offer was asked to approve it.
- The requester and the person it is about are now left out of the reminder, escalation, next-turn and delegate notices (src/domains/approvals/application/services/run_approvals.rs:713, used at :234, :282, :663, :741). If the direct approver is the requester, HR or finance is told instead (:762).
- This applies to every approval type, not only offers.
- Test: offer_flow_tests `whoever_submitted_an_offer_is_never_asked_to_approve_it`.

CHOICES FOR THE USER TO CONFIRM
- A merge is blocked while a request waits. A request recorded on one record still does not cover its unmerged duplicate.
- Conversion withdraws unaccepted offers and keeps accepted ones.
- Moving a card back from Rejected does not restore the cancelled interviews, the same as withdrawn offers.
- Departed hires' tasks are hidden from "my tasks" and the report. The onboarding board still lists those people.
- Without `employees.view`, HR learns only whether the person still works there or used to. If they still work there, someone with the permission has to link the application.
- A scorecard for a cleared record is refused outright, rather than saved with the note dropped.
- The `hired_count` rule and the consent text are unchanged.

NOT DONE
- Phone numbers already corrupted by finding 4 are not repaired. The dev tenant has no candidates.
- Offers still open on applications converted before this fix are not swept. Answering them is now refused.

VERIFICATION
- `cargo test --lib -- domains::ats:: domains::approvals:: testing:: shared::tenancy:: shared::notifications:: domains::leave:: domains::cash_advance:: domains::overtime:: domains::reimbursement::` gave 453 passed, 0 failed (ats 167, approvals 13). The last four domains were added because they use approval notices.
- `npx vitest related --run` on the 7 changed frontend files gave 63 passed.
- `npx vitest run resources/js/architecture.test.ts resources/js/shared/components/layout/tour.test.ts` gave 113 passed.
- `npm run types:check`, `npm run check`, `npm run build`, `cargo clippy --all-targets` and `cargo fmt --check` are all clean. `cargo fmt` ran after the Rust tests and only reformatted my own files. I also ran `vp check --fix` on useOnboarding.ts.

CLEANUP
- No migration was added and no dev tenant data changed. A read-only query found 0 data requests, so none are stranded on merged records.
- Database names equal the baseline (ignoring agentic_ai_sas_test_*).
- Roles equal the baseline except `esas_t76280019a4764272b57df50ef172f6ce_aitools`, which belongs to another project and was left alone.
- storage/app/private/tenants holds only the dev tenant 76280019-..., with no 6f1c2a52-* folders.
- No test processes are left running. Logs and fix3-PROGRESS.md are in the work directory.
