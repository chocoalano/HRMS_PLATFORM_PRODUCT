# Hasil perbaikan batch 6 (LMS)

Laporan agen perbaikan; verifikasi ulang dicatat di laporan akhir.

All 11 LMS findings (S1-S3, R1-R8) were confirmed by a test that failed first, then fixed. The recorded decision (moving people to a newer course version) was not built. No migration was added, so the dev tenant did not need migrating. No git commands, no `.env` edits.

Base folder: /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS. In the list below, `lms/` means /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS/src/domains/lms/ and `js/` means /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS/resources/js/domains/lms/. "Service" means lms/application/services/.

## Per finding

**S1 - short certificate validity reassigns the course the next day. Confirmed.**
- Before: 1 month with 30 days was accepted; `lms:daily` the next day created round 2.
- Fix: lms/domain/policies.rs:88 refuses `renew_days` above 15 x validity months (new `RenewsTooSoon`, errors.rs:16, message at handlers.rs:60). `renewal_window` (policies.rs:299, used in chase_learning.rs `renewable`:56) caps rows already saved at half the certificate's life. Hint updated in js/components/DetailsCard.vue:151.
- Tests: `policy_tests::a_certificate_is_not_renewed_right_after_it_is_earned`, `quiz_tests::a_short_certificate_is_not_renewed_the_day_after_it_is_earned`.

**S2 - stale quiz clock after browser Back. Confirmed.** I checked that Inertia's popstate handler restores props from history.
- Before: no reload was asked for, and new remaining seconds were ignored.
- Fix: js/composables/useQuizSitting.ts:104 reloads `quiz` on mount; :81 watches id and remaining seconds, and clears the answers only when the attempt changes.
- Test: lms.test.ts "asks the server for the time left again when the page comes back".

**S3 - reports fail past 65,534 enrolments. Confirmed.**
- Before: `too many arguments for query: 70001`.
- Fix: `progress`, `attempts` and `of_enrollments` query in chunks of 10,000 (records.rs:8 and the three postgres repositories), keeping the previous ordering.
- Test: `repository_tests::reports_read_more_enrollments_than_one_query_can_name`.

**R1 - cancel racing with finishing. Confirmed, both scenarios.**
- Before: cancel succeeded over a completion; a cancelled row got completed and certified; a reinstated, fully done row stayed "in_progress".
- Fix: cancel also takes the study lock and re-reads (assign_courses.rs:408). `complete` filters `cancelled_on IS NULL` and returns bool (postgres_enrollment_repository.rs:209; study.rs `complete_if_done` stops on false). Reinstating calls `complete_if_done` (assign_courses.rs:360).
- Tests: `race_tests::a_course_finished_while_it_is_being_taken_back_stays_finished`, `race_tests::a_course_taken_back_while_it_is_being_finished_gives_no_certificate`, `quiz_tests::a_course_assigned_again_with_everything_done_is_completed`, plus a new assertion in `repository_tests::another_scope_sees_nothing...`.

**R2 - lesson edits use a row read before the lock. Confirmed.**
- Before: a title edit wrote the old file path back; removing a lesson left the new file on disk; a lesson was added to a removed chapter.
- Fix: manage_content.rs `chapter_of_draft`:42 and `lesson_of_draft`:335 re-read after the lock. This also covers rename, move and remove of chapters.
- Tests: `race_tests::a_new_title_does_not_bring_back_a_replaced_file`, `removing_a_lesson_lets_go_of_the_file_it_holds_by_then`, `a_lesson_is_not_added_to_a_chapter_removed_meanwhile`.

**R3 - clock freezes after a failed send. Confirmed.**
- Before: the clock stayed at 65 where 60 was expected.
- Fix: useQuizSitting.ts:53-57 restarts the clock, retries every 5 s once time is up, and does nothing after the page is gone.
- Test: lms.test.ts "keeps counting when the answers did not get there, and tries again at the end".

**R4 - PDF reading stops counting after 5 minutes. Confirmed in the test harness only, not in a browser.**
- Before: 10 beats where 21 were expected.
- Fix: js/composables/useHeartbeat.ts:29-32: a focused iframe in a focused window counts for 15 minutes after the last touch.
- Test: lms.test.ts "counts someone reading in the page viewer...".

**R5 - no bell when assigned again. Confirmed.**
- Before: 1 notice where 2 were expected.
- Fix: the assignment key now includes the assignment date and due date (assign_courses.rs:114); the due-soon key includes the assignment date (chase_learning.rs:287). The overdue keys cannot collide, because a new due date cannot be in the past, so they are unchanged.
- Test: `service_tests::someone_assigned_again_is_told_again`.

**R6 - ODP with macros accepted. Confirmed.**
- Before: the upload was accepted with no error.
- Fix: lms/infrastructure/lesson_shelf.rs:59 and :87 refuse files under `Scripts/` or `Basic/`. The empty library lists (`script-lc.xml`, `script-lb.xml`) are allowed.
- Test: `flow_tests::a_presentation_that_carries_macros_is_not_taken`.

**R7 - departed, never-opened shows "Sedang berjalan". Confirmed.**
- Before: it read `in_progress`.
- Fix: the due date is ignored for anyone not working here (report_learning.rs:356, lms/delivery/http/responses.rs:337). The report and editor now use the same rule, including for people not yet started.
- Test: `quiz_tests::whoever_left_without_opening_a_course_did_not_start_it` (report, CSV and editor).

**R8 - daily job work only grows. Confirmed; the load itself was not measured.**
- Before: a run with nothing to do still took 1 study lock and 1 course lock.
- Fix: chase_learning.rs skips rows with nothing to do before any transaction (`renewable`:56, `owed`:186) and loads people once per run (:43).
- Test: `race_tests::the_daily_job_takes_hold_only_of_what_it_has_something_to_do_with`.

The new test file is lms/tests/race_tests.rs (declared in lms/mod.rs). It uses port doubles to make the other person's change at the exact moment, and to count locks.

## Business choices for the user
1. Renewal can be set at most half the validity ahead (15 days per month). The default of 30 days now needs validity of at least 2 months. A course already saved above the limit cannot save any setting until that number is lowered.
2. Assigning again someone who had already finished everything completes them at once, with the certificate dated today. They get the certificate notice, not a "please finish by" one.
3. Cancel and reassign on the same day with the same due date sends no second notice.
4. PDF reading counts for up to 15 minutes without a touch, only while the window has focus.
5. A quiz that cannot send at time zero retries every 5 seconds.
6. ODP files with empty macro library lists are still accepted.

## Left / not verified
- S2, R3 and R4 were not tried in a real browser. R4 depends on `document.hasFocus()` being true while the PDF viewer has focus.
- R6 was not checked against a real LibreOffice export (not installed).
- S2 adds one extra request each time the quiz page opens with an attempt running.
- Already-bad rows are not repaired automatically. A reinstated-but-stuck row heals if L&D cancels and assigns again; a row that is both cancelled and completed stays as it is.
- Other domains also query by id lists; I did not examine whether any can pass 65,535.

## Test commands and results
- `cargo test --lib -- domains::lms:: testing:: shared::tenancy::` - 150 passed, 0 failed (39 are LMS; 13 new Rust tests).
- `npx vitest related --run resources/js/domains/lms/composables/useQuizSitting.ts resources/js/domains/lms/composables/useHeartbeat.ts resources/js/domains/lms/components/DetailsCard.vue resources/js/domains/lms/pages/lms.test.ts` - 37 passed (3 new).
- `npx vitest run resources/js/architecture.test.ts resources/js/shared/components/layout/tour.test.ts` - 113 passed.
- `cargo clippy --all-targets` clean; `cargo fmt --check`, `npm run types:check`, `npm run check`, `npm run build` all exit 0.
- The full `cargo test` and `npm test` were not run; that is yours to do.

## Cleanup proof
- Database list (excluding `agentic_ai_sas_test_*`) against `db_baseline.txt`: no difference.
- Roles against `role_baseline.txt`: the only extra is `esas_t76280019a4764272b57df50ef172f6ce_aitools` (the other project's, left alone). Nothing needed dropping.
- `storage/app/private/tenants/6f1c2a52-*`: no matches.
- Progress file and `f6-*` logs: /Users/ict/.claude/projects/-Users-ict-Documents-MyProjects-LARARUST-ERP-PLATFORM/a1150e80-789a-435b-82bc-c8efb5197d14/work/fix6-PROGRESS.md (logs in the same folder).
