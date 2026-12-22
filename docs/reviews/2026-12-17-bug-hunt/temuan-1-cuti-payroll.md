Bug hunt: leave, overtime, reimbursement, cash advance, payroll.

Paths are under `/Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS/src/domains/`. Every finding comes from reading the code path. Nothing was run, so none is reproduced by a test. No project files were changed.

## KRITIS

**1. Lock freezes a stale preview**
`payroll/application/services/run_cutoff.rs:512` (the check is at :561-588)
- `lock()` takes the draft lines and only re-checks that the draft's claims, installments and withdrawals are still payable or due. It does not notice overtime approved or voided, unpaid leave approved or voided, a salary recorded, a new hire, or a statutory or rate change since `prepare`.
- Readiness blockers for pending requests disappear once the request is approved, so the lock succeeds.
- Example: salary 8,650,000. Prepare while a 2h workday overtime request is pending, approve it, then lock. The snapshot lacks Rp175,000 (8,650,000 × 420 / 20,760). The next period reads only its own window, so it is never paid. Voided overtime is paid anyway.
- Certainty: high.
- Fix: in `lock`, re-run `simulate` and `compose`, compare the lines with the draft, and return `Stale` on any difference. Widen the `Stale` message, which names only claims and installments.
- Test: prepare, approve overtime (and separately record a salary), lock, expect `Stale`.

## TINGGI

**2. Overtime and unpaid leave for days of a locked period are lost**
`overtime/application/services/request_overtime.rs:74-80`, `leave/application/services/request_leave.rs:111`, `payroll/infrastructure/domain_records.rs:25`
- Overtime may be backdated 7 days and leave 30 days. Neither checks for a locked period, and payroll reads only `from..to`.
- A period can also be locked before it ends, because nothing blocks `to >= today`.
- Example: lock on the 28th, then work 2h overtime on the 30th and have it approved: Rp175,000 is never paid. Unpaid leave is never deducted. Voiding deducted leave after the lock never refunds it.
- `docs/TASKS/05` line 58 says payroll does not accept requests once the cutoff is locked, but there is no refusal or warning.
- Certainty: high on the code. I found no carry-forward or correction design.
- Fix: either refuse or flag requests dated inside a fixed period, or carry approved and uncarried items into the next period, as claims already are. Also block locking before `to`.
- Test: lock a month, request overtime inside it, expect a refusal, or a line in the next preview.

**3. Changing the cut-off day double-counts or skips days**
`payroll/application/services/run_payroll.rs:55`, `payroll/domain/policies.rs:49`
- `save_cutoff` has no guard, and periods are derived from the current setting alone.
- Example: January is locked as 1-31, then cut-off is set to 20. February becomes 21 Jan to 20 Feb. Overtime on 25 Jan is paid twice (+175,000) and unpaid leave on 21-31 Jan is deducted twice. The reverse change skips days.
- From my earlier reading, the overview also shows recomputed dates rather than the stored ones for locked periods (I did not re-check this).
- Certainty: high.
- Fix: derive `from` as the previous fixed period's `to` + 1, or refuse the change while that would overlap.
- Test: lock January, change the cut-off, check that February's `from` is 1 Feb.

**4. Tightening carry-over rules mid-year wipes balances at once**
`leave/application/services/keep_leave.rs:97`, `leave/domain/policies.rs:92`
- `date_terms` keeps the old `carry_since` even when `carry_max` or the expiry month changes. This contradicts its own doc comment ("set afresh when they change") and the field doc ("A year that had already begun is left as it was").
- Saving the type runs accrual immediately (`leave/delivery/http/handlers.rs:~450`), which writes the expiry.
- Example: `carry_max` 10 since 2025 and 10 days brought into 2027. In June HR sets 3, and -7 is written immediately. This happens even if all 10 carried days were already used, because `carried()` ignores current-year use. The balance drops from 12 to 5.
- Certainty: high.
- Fix: reset `carry_since` to today when `carry_max` or `carry_expiry_month` changes.
- Test: that scenario, expect no expiry row.

**5. Carry expiry uses approval date, not leave date**
`leave/application/services/request_leave.rs:678`, `leave/domain/policies.rs:116`
- `Used` rows get `effective_on = today` (the approval date). `at_stake` counts carried days as used by that date, and the expiry job ignores pending requests.
- Example: carried 6, deadline 30 June, quota 12. Leave for 25-29 June is requested on 20 June and approved on 2 July. On 1 July the job expires all 6, then approval deducts 5 from the new quota. The balance is 7 instead of 12.
- The reverse also happens: leave taken after the deadline but approved before it consumes carried days.
- Certainty: high.
- Fix: set `effective_on` to the leave start date, and hold expiry back for pending requests that start before the deadline.
- Test: the June/July case.

**6. Cash advance request reveals the employee's salary to the approver**
`cash_advance/application/services/request_cash_advance.rs:~162`
- The approval check reads "X dari paling banyak Y", where Y = `ceiling_months` × (basic + fixed allowance) (`payroll/infrastructure/payroll_wages.rs`, `cash_advance/domain/policies.rs:11`).
- The approval inbox shows these checks to whoever decides (`resources/js/domains/approvals/components/TurnContext.vue`). By the page's own guide that is the line manager, who has no payroll permission.
- With the default ceiling of 3, salary = Y / 3.
- Certainty: high on the code. Whether managers may see pay is a product rule, but payroll access is otherwise restricted to company-wide permissions.
- Fix: show only "within the limit" in the check. Show the figure only to payroll holders.
- Test: a manager's inbox payload does not contain the ceiling figure.

## SEDANG

**7. Early settlement can race a payroll lock and charge twice**
`cash_advance/application/services/request_cash_advance.rs:369`, `cash_advance/infrastructure/postgres_cash_advance_repository.rs:219` and `:238`
- The lock does not take the cash-advance employee lock. `settle_early` reads `cutoff_id = null`, the lock then attaches the installment, and `set_installment` filters only on id and status, so it still marks it Settled.
- The borrower pays it off and the locked snapshot also deducts it.
- Certainty: high by reading (read committed). It needs two finance actions at the same moment.
- Fix: require `cutoff_id IS NULL` in the settle update and roll back if the row count is short.
- Test: attach between the read and the write at repository level; the update must touch 0 rows.

**8. Reopening an older period moves its claims and installments into a new period**
`payroll/application/services/bridge_export.rs:623`, `run_cutoff.rs:143`
- `reopen` does not care whether later periods are fixed, and readiness only checks the immediately previous month.
- Example: October and November are acknowledged, then October is reopened. December can be prepared and locked before October is re-locked. It takes October's already-paid claims and already-deducted installments again.
- Certainty: high on the code. The money effect depends on how finance applies the October v2 file.
- Fix: block locking while any earlier period is in preview.
- Test: reopen October, lock December, expect a blocker.

**9. Switching accrual yearly/monthly mid-year grants twice**
`leave/application/services/keep_leave.rs:89-95`, `due()` in `leave/domain/policies.rs`
- The period keys differ (`accrual:2027` and `accrual:2027-06`).
- 12 days yearly, then monthly from June, gives 19 days. Monthly, then yearly, gives about 17-18.
- Certainty: high.
- Fix: subtract what was already granted this year, or start the new mode next year when a grant exists.
- Test: switch in June, expect a total of 12.

**10. Approved cash advances can be paid to someone who has left**
`cash_advance/application/services/request_cash_advance.rs:300`
- `disburse` and `decide` never check that the person still works there. Unlike leave and overtime, there is no close-departed job.
- Certainty: high on the code.
- Fix: refuse disbursement when the person is not here, and close open advances on departure.
- Test: approve, offboard, disburse, expect a refusal.

**11. Overtime pays the gap between two attendance stretches**
`overtime/infrastructure/attendance_adapter.rs:60-61`, `counted()` in `overtime/domain/policies.rs`
- It takes the earliest clock-in and latest clock-out across all overlapping stretches.
- Example: stretches 08:00-18:30 and 21:30-22:00 with an approved 18:00-22:00 window pay 4h, although 1h was seen.
- Certainty: high.
- Fix: sum the overlap of each stretch with the window.
- Test: that case, expect 60 minutes.

## RENDAH

**12. Collective leave is lost when it overlaps a pending request**
`leave/application/services/collective_leave.rs:105`
- A day covered by a Pending request is not deducted. If that request is later rejected or cancelled, it is never deducted. Voiding approved leave behaves the same.
- Certainty: high.
- Fix: re-run the collective deduction on reject, cancel and void.
- Test: pending request, add collective day, reject, expect the deduction.

**13. A failed-deduction exception can stay open forever**
`payroll/application/services/bridge_export.rs:505`
- After early settlement the installment is Settled, and both Postpone and Waive require Failed.
- Certainty: high.
- Fix: close the exception on settlement.
- Test: fail, settle early, expect the exception closed.

**14. Acknowledgement replay accepts a different total**
`payroll/application/services/bridge_export.rs:392`, `payroll/delivery/http/handlers.rs` (`api_payroll_acknowledgements`)
- The same reference with another total returns success with `replayed: true`, and the API echoes the wrong total back.
- Certainty: high.
- Fix: compare with `acknowledged_total` and refuse on mismatch.
- Test: replay with total + 1.

**15. The same receipt can be claimed by two employees at once**
`reimbursement/application/services/request_reimbursement.rs:164-168`
- The advisory lock is per employee, and `receipt_sha256` has only a non-unique index.
- Certainty: high; the window is narrow.
- Fix: also take an advisory lock on the receipt hash.
- Test: two concurrent submissions, one must be refused.

## Product decision, not counted as a bug
The cash advance ceiling applies per advance. With `max_open` above 1, total borrowing can reach `max_open` × the ceiling. The design spec (K1) does not say whether it should be cumulative.

## Not examined
- **Frontend:** the leave, overtime, reimbursement and payroll pages, components and composables. I read only the cash-advance page and the `routes.ts` files, so contract mismatches there are unchecked.
- **Tax and labour rules:** PPh 21, BPJS and THR formulas were not re-verified numerically (`statutory` is outside this area). The overtime multiplier table was not rechecked against PP 35/2021 test vectors beyond a first read.
- **Outside this area:** `earned_wage`, apart from how payroll consumes it; accounting delivery; most of `reconcile_accounting`; the receipt OCR reader; the mobile app code.
- **Shared dependencies:** the approvals engine and attendance, only as far as these domains call them.
- **Runtime:** no tests, builds or database queries.