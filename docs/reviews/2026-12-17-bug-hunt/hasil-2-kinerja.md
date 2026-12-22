# Hasil perbaikan batch 2 (kinerja)

Laporan agen perbaikan; verifikasi ulang dicatat di laporan akhir.

All 12 performance findings are fixed. Final runs are green and the dev tenant is migrated.
H = /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS. SVC = H/src/domains/performance/application/services. JS = H/resources/js. Rust tests are in H/src/domains/performance/tests/.

PER FINDING

1. "1.500" saved as 1,5 (high) - CONFIRMED
- Before: targets went to the server as typed, and 5 money-field tests failed the same way.
- Fix: typedNumber/typedRupiah in JS/shared/lib/format.ts:122-140, used by:
  - JS/domains/performance: schemas/performance.ts:169-180, composables/useGoals.ts, components/CheckinDialog.vue:49 and GoalDialog.vue (both now show "Dibaca X.")
  - JS/domains/cash-advance: composables/useCashAdvance.ts:14, pages/cash-advance/Index.vue:54
  - JS/domains/reimbursement/composables/useReimbursement.ts:20,125-127
  - JS/domains/earned-wage: composables/useEarnedWage.ts:20,95-97, pages/earned-wage/Index.vue:25
  - JS/shared/composables/useDecision.ts:31 (approved amount)
  - JS/domains/ats/schemas/onboarding.ts:142 (salary)
- Tests: performance "reads a typed number the Indonesian way..."; "sums typed with thousands dots..." (cash-advance, reimbursement, earned-wage pages); useDecision "sends an agreed sum typed with thousands dots..."; ats "takes a salary typed with thousands dots...".
- Checked and not changed: payroll salary and cutoff totals, ATS requisition/offer salary and source costs (already strip dots); server statutory percent/amount parsing; leave grant days, approval hours, ATS due days, retention months/years (values never reach thousands); attendance coordinates (real decimals); attendance radius, shifts, LMS integers (server rejects "1.000"); performance weights and calibration score (1-5); employee import (dates only); mobile earned wage (digits only); kiosk PIN.

2. Direction change keeps the old actual - CONFIRMED
- Before: actual stayed (400000, 2026-12-14).
- Fix: H/src/domains/performance/infrastructure/postgres_goal_repository.rs:199-207.
- Test: a_number_recorded_for_one_direction_is_not_scored_under_another.

3. Calibration refusal made the input vanish - CONFIRMED
- Before: the panel was re-created when the revision changed.
- Fix: JS/domains/performance/composables/useResults.ts:80-112, components/CalibrationPanel.vue:53 (notice plus "Muat versi terbaru"), pages/performance/Calibration.vue:79.
- Tests: calibration.test.ts "stays the same panel while a person moves on..."; pages.test.ts "keeps what was typed when another member saved first...".

4. Reused notice keys - CONFIRMED
- Before: no new notice for a meeting A-B-A, a moved review, a re-appointed committee member or a re-proposed peer.
- Fix: a unique key per telling, and settle_under (H/src/shared/notifications/mod.rs:141) marks the older ones read.
  - SVC/manage_meetings.rs:190-200,402 (re-planning a cancelled meeting now notifies)
  - manage_action_items.rs:34,66
  - manage_peers.rs:202,356
  - calibrate_results.rs:54,146
  - run_reviews.rs:238
  - manage_participants.rs:65 (plan returning to a former manager)
- Tests: a_meeting_or_task_that_goes_back_to_how_it_was_is_told_again, a_member_put_back_on_the_committee_is_told_again, a_new_manager_who_had_other_reviews_to_fill_in_is_told_of_the_moved_one, a_peer_proposed_again_or_answered_again_is_told_again.

5. Peer limit of 10 - CONFIRMED
- Before: 11 counted.
- Fix: SVC/manage_peers.rs:304.
- Test: a_turned_down_peer_cannot_be_approved_past_the_limit.

6. Goal writes and check-ins not serialised against a stage change - CONFIRMED
- Before (fix temporarily removed, then restored): a check-in landed (Ok(1)) while reviews were being opened.
- Fix: the cycle lock is taken before reading, and lock_plan is removed (SVC/manage_goals.rs:282,394,606,687). Check-ins re-check permission, status and measures inside the transaction (manage_checkins.rs:155-170).
- Test: a_goal_is_neither_changed_nor_recorded_past_reviews_being_opened.

7. New manager never asked to review - CONFIRMED (both cases)
- Before: not asked.
- Fix: new column asked_at_opening (migration H/database/tenant/2026_12_17_280000_remember_who_was_reviewed_at_opening.rs, NEWEST_MIGRATION bumped). Missing manager reviews are reconciled even when the line did not change (SVC/run_reviews.rs:99,155-240; manage_participants.rs:85).
- Tests: a_manager_named_after_a_time_without_one_is_asked_to_review, a_manager_who_had_not_started_when_the_line_changed_is_asked_once_they_do.

8. Old manager's notices stay unread - CONFIRMED
- Before: both "menunggu persetujuan" notices stayed (fix temporarily removed), and the review notice stayed.
- Fix: SVC/manage_participants.rs:124-125, manage_goals.rs:179, run_reviews.rs:221-226. Sibling fixed: peer-proposal notices and reminders (manage_peers.rs:213-245).
- Tests: a_former_manager_is_left_with_no_notice_and_is_told_again_on_return, a_former_manager_with_nothing_else_to_review_is_not_left_asked.

9. Former manager reads goals and self assessment - CONFIRMED
- Before: the form returned the goals.
- Fix: SVC/run_reviews.rs:347.
- Test: a_former_manager_reads_nothing_of_what_the_person_says_after_the_change.

10. History dates in UTC - CONFIRMED
- Before: "2026-12-14T23:30:00Z" instead of 2026-12-15.
- Fix: H/src/domains/performance/delivery/http/responses.rs:236.
- Same defect fixed in two places outside performance: JS/domains/ats/pages/ats/Candidate.vue:47 and JS/domains/employees/components/HistoryCard.vue:65 (new formatDayOf in format.ts; both tests failed first).
- Tests: the_history_dates_an_answer_by_the_companys_day, plus one "company day" test each in ats candidates.test.ts and employees pages.test.ts.

11. Adding participants half-succeeds - CONFIRMED
- Before: one of the two was added.
- Fix: SVC/manage_participants.rs:270 (one transaction), H/src/domains/performance/delivery/http/handlers.rs:460.
- Test: people_added_together_are_added_all_or_not_at_all.

12. "Penilaian saya" loads every assignment - CONFIRMED by reading the code; speed not measured
- Fix: H/src/domains/performance/infrastructure/postgres_review_repository.rs:107-150 and SVC/run_reviews.rs:260,279.
- Test: the_cycles_asking_a_reviewer_are_named_once_each. It could not fail before the fix, because the query did not exist and it would not compile.

The 360 anonymity design and the recorded decision (no final score when a goal set is unapproved) are unchanged; they are for the user.

BUSINESS CHOICES FOR THE USER
- A dot followed by exactly three digits means thousands: "1.500" is 1500, while "1.5" and "0.500" stay decimals. One and a half with three decimals must be typed with a comma. Money fields also accept "Rp".
- Any direction change clears the recorded actual. Check-in history is kept, and target or unit changes keep the actual.
- After a refused calibration save, "Muat versi terbaru" replaces what was typed with the latest version.
- A committee member is notified only when newly added, not when their departments change.
- Goal writes and check-ins in one cycle now queue behind a single lock.
- Someone nobody reviewed when reviews opened is never added later. No manager review is added for someone who has left or not started.
- A former manager keeps their own answers but not the goals or self assessment. The manager on record at publication keeps access.
- Adding several participants is all or nothing, including when one already takes part.

LEFT / LIMITS
- A new manager learns of peer proposals already waiting only at the next periodic reminder.
- A reminder already sent for a period is not re-sent after a change A-B-A (action items, approvals, reviews).
- A manager review already lost to the old bug in a running cycle is not restored, because the backfill reads surviving assignments. The dev tenant has no participants.
- The SSO-AUTH dev server was already running and I did not touch it. Restart it if it has not picked up the new code.

COMMANDS AND COUNTS (run in H)
- cargo test --lib -- domains::performance:: testing:: shared::tenancy:: shared::notifications:: -> 197/197 passed.
- npx vitest related --run <the 16 changed source files> -> 401/401 (27 files).
- npx vitest run resources/js/architecture.test.ts resources/js/shared/components/layout/tour.test.ts -> 113/113.
- cargo clippy --all-targets, cargo fmt --check, npm run types:check, npm run check, npm run build -> all clean.

DEV TENANT
- From SSO-AUTH: cargo run -- tenants:migrate pt-sinergi-abadi-sentosa (exit 0).
- Before: 96 migrations, newest 270000, no column. After: 97, newest 280000, asked_at_opening boolean not null default false.

CLEANUP
- Database names equal db_baseline.txt (ignoring agentic_ai_sas_test_*).
- Role names equal role_baseline.txt except one extra, esas_t76280019a4764272b57df50ef172f6ce_aitools. It is not an HRMS test role (it looks like the AI-TOOLS project's), so I left it.
- No storage/app/private/tenants/6f1c2a52-* remains.
- One early run of the concurrency test hung on a mistake in the test itself. I cancelled that one blocked query (pg_cancel_backend) in its own hrmstest_ database, then fixed the test.
- No git commands were run and no .env was edited.
- Logs and progress notes are in /Users/ict/.claude/projects/-Users-ict-Documents-MyProjects-LARARUST-ERP-PLATFORM/a1150e80-789a-435b-82bc-c8efb5197d14/work (fix2-PROGRESS.md, f2-*.log).
