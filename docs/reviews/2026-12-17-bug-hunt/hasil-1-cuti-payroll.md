# Hasil perbaikan batch 1 (cuti, payroll, kasbon, klaim, lembur)

Laporan agen perbaikan, diverifikasi ulang: 465 tes Rust dan 113 tes vitest lulus, clippy dan fmt bersih.

All 15 findings were confirmed, reproduced by a test and fixed. Final run of the touched modules: 465 passed, 0 failed.

Base path for file references: /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS/src/domains/

## Per finding (what the test showed before the fix; change; test)

1. CRITICAL, stale lock. Before: lock returned Ok(Locked), expected Err(Stale). `lock()` now holds an inputs lock, recomposes the period and refuses any difference in lines, dates or failed deductions; wider Indonesian message. `payroll/application/services/run_cutoff.rs:525,544-621`, `payroll/infrastructure/postgres_cutoff_repository.rs:20,38`. Tests `a_lock_is_refused_when_overtime_was_agreed_to_after_the_preview`, `a_lock_is_refused_when_a_salary_or_a_hire_came_after_the_preview` (cutoff_tests.rs).
2. HIGH, locked periods. Request, approval and void of overtime and unpaid leave are refused in a locked, exported or acknowledged period, on web and API. The fix was written before the tests were seen failing; with the guard disabled all 4 failed. `payroll/infrastructure/pay_calendar.rs:31`, `overtime/application/services/request_overtime.rs:121,271,330,431`, `leave/application/services/request_leave.rs:173,501,523,601`, warning at `run_cutoff.rs:165`. Tests in `payroll/tests/closed_period_tests.rs`: `a_locked_period_takes_no_overtime_and_no_leave_without_pay`, `what_a_locked_period_paid_or_took_is_not_voided`, `what_still_waits_when_a_period_is_fixed_may_only_be_rejected`, `a_period_that_has_not_ended_says_what_locking_it_closes`.
3. HIGH, cut-off day change. Before: period dates came out as 21/11-20/12 and 01/01-31/01 (overlap and gap). Fixed or once-reopened periods keep their dates and neighbours are clamped to them; earned wage uses the same window. `payroll/domain/policies.rs:72`, `run_payroll.rs:134`, `figure_accrual.rs:30`. Tests `a_new_cut_off_day_neither_counts_a_day_twice_nor_skips_one`, `a_later_cut_off_day_leaves_no_day_out_and_a_draft_made_before_it_is_stale`.
4. HIGH, carry rules mid-year. Before: -12 days wiped at once. `leave/application/services/keep_leave.rs:98`. Test `tightening_the_carry_over_in_a_year_leaves_that_year_as_it_was`.
5. HIGH, carry expiry by approval date. Before: 5 of 7 carry tests failed. Leave is now booked on its own date, expiry waits for pending requests, and collective leave and the new-year cap were fixed the same way. `leave/domain/policies.rs:118,159,171`, `request_leave.rs:484,553`, `collective_leave.rs:203`. Tests in `leave/tests/carry_tests.rs`.
6. HIGH, salary leak. Before: the approver's check showed "Rp 30.000.000". Now "{principal}, masih dalam batas". `cash_advance/application/services/request_cash_advance.rs:164`; migration `database/tenant/2026_12_17_260000_...` cleans stored checks. Test `what_an_approver_reads_does_not_give_the_salary_away`.
7. MEDIUM, early settlement vs lock. Before: the repository settled an installment a period had taken. `postgres_cash_advance_repository.rs:208,232`, `request_cash_advance.rs:483`. Test `an_installment_a_period_has_taken_is_not_settled_beside_it` (repository level, not a live race).
8. MEDIUM, reopened period. Before: the later period was lockable. `run_cutoff.rs:159`. Test `a_later_period_is_not_locked_while_an_earlier_one_is_open_again`.
9. MEDIUM, accrual switch. Before: a year already given whole got monthly grants again. `leave/domain/policies.rs` `due()`. Test `a_year_whose_quota_changes_how_it_arrives_is_given_once`.
10. MEDIUM, departed borrower. Before: no refusal. Approval and disbursement refused; new hourly job `cash-advances:close-departed`. `request_cash_advance.rs:241,273,288,394`, `cash_advance/application/jobs.rs:15`. Test `nothing_more_is_lent_to_someone_who_has_left`.
11. MEDIUM, overtime gap paid. Before: 240 minutes, expected 60. `overtime/domain/policies.rs:94`, `overtime/infrastructure/attendance_adapter.rs:61`. Test `the_time_between_two_stretches_at_work_is_not_paid`.
12. LOW, collective leave lost. Before: balance 12, expected 11. `leave/application/services/collective_leave.rs:106,186`, `request_leave.rs:441,488,625`. Test `a_collective_day_is_taken_once_the_leave_that_covered_it_falls_away`.
13. LOW, stuck exception. Before: Open, expected Resolved. `request_cash_advance.rs:491`, `payroll/infrastructure/payroll_wages.rs`, `postgres_cutoff_repository.rs:387`; new migration `2026_12_17_270000_close_deduction_exceptions_of_settled_advances.rs` closes ones already stuck (SQL checked on temp tables, rolled back). Test `settling_early_closes_the_failed_deduction_of_that_advance`.
14. LOW, replay with another total. Before: accepted. `payroll/application/services/bridge_export.rs:397`; web and API refuse (API 409 `duplicate_acknowledgement`). Test `an_acknowledgement_repeated_with_another_total_is_refused`.
15. LOW, same receipt twice. Before: the second employee's claim with the same file was accepted. `reimbursement/application/services/request_reimbursement.rs:167`, `reimbursement/infrastructure/postgres_reimbursement_repository.rs:34`. Test `one_receipt_sent_by_two_people_at_once_is_taken_once`.

The "product decision" item (cumulative advance ceiling) was not changed.

## Business choices for the user
- Locking a period that has not ended is warned about, not blocked.
- Paid leave is still accepted in locked periods. Changing a locked period needs a reopen. Pending items there can only be rejected (auto-approval escalates them).
- After a cut-off day change, one period may be shorter or longer than a month.
- A changed carry cap or expiry month starts over from today, so the running year keeps its balances.
- Days already booked are spared by the new-year cap. Days about to lapse cannot be requested after the deadline, so "Saldo tidak cukup" may quote less than the displayed balance.
- The advance check hides the ceiling from everyone, payroll holders included.
- Only an earlier period that was locked once and reopened blocks later ones, plus the month just before if still a draft.
- Accrual switch: each year's quota is given once; monthly-to-yearly tops up the difference.
- Departed borrower: pending advances are cancelled for left or suspended; approved but unpaid ones only for left; active ones stay.
- A stretch without clock-out is counted from clock-in to the window end and flagged.

## Left open
- Nothing is corrected retroactively: overtime or unpaid leave already missed by locked periods, leave granted twice, and balances already wiped or expired wrongly (findings 4, 5, 9) need HR/payroll review.
- A salary or hire saved in the instant between the lock's recompute and its commit is not locked out; only overtime and leave decisions share the lock.
- Test harness limitation: each pool is one connection inside a never-committed transaction, so `tokio::join!` tests elsewhere do not truly run concurrently. The finding 15 test works around it by committing by hand and restoring the framework's internal savepoint name `laravel_checkout`; a framework upgrade could break it.

## Mobile app
Read `MOBILE-APPS/ess_mobile`: it shows the API's `error.fields` text, so the new 422 messages display as they are, and it does not call the acknowledgement endpoint. No change.

## Commands and counts (from HRMS)
- `cargo test --lib -- domains::leave:: domains::overtime:: domains::payroll:: domains::cash_advance:: domains::reimbursement:: domains::organization:: domains::earned_wage:: domains::approvals:: testing:: shared::tenancy::` : 465 passed, 0 failed (954 filtered out)
- `npx vitest run resources/js/architecture.test.ts resources/js/shared/components/layout/tour.test.ts` : 113 passed
- `cargo clippy --all-targets` clean; `cargo fmt --check` clean; `npm run types:check`, `npm run check`, `npm run build` pass
- No frontend source files changed; full `cargo test` and `npm test` were not run; no git commands.

## Dev tenant and cleanup
- `cargo run -- tenants:migrate pt-sinergi-abadi-sentosa` (in SSO-AUTH): HRMS migrations 94 to 96, latest 250000 to 270000. It has 0 payroll exceptions and 0 cash advance approvals, so the two data repairs changed no rows.
- Roles equal the 50 in the baseline. Databases equal the 13 in the baseline plus one `agentic_ai_sas_test_*` of another project, left alone.
- Removed `HRMS/storage/app/private/tenants/6f1c2a52-*`.
- Logs and progress file: /Users/ict/.claude/projects/-Users-ict-Documents-MyProjects-LARARUST-ERP-PLATFORM/a1150e80-789a-435b-82bc-c8efb5197d14/work/

