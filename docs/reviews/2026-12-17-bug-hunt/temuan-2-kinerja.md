Bug hunt, performance area of HRMS. Read-only: no project file was changed, and no cargo, npm, database or git writes ran. One throwaway node probe ran in the scratchpad and was removed. All findings come from reading code; none was reproduced in a running app or test.

Counts: kritis 0, tinggi 1, sedang 3, rendah 8. I found no direct break of the 360 anonymity promise.

Paths below are relative to nothing; R = /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS.

## Tinggi

### 1. "1.500" (Indonesian thousands) is silently saved as 1,5
- Where: R/src/domains/performance/domain/goal.rs:38-49 (`Decimal::parse`), R/resources/js/domains/performance/schemas/performance.ts:171 (`isNumber`), display at :141 (`number()`).
- Scenario: the app shows values as "1.500" and "500.000". A user types the same way in a KPI target or a check-in value. `[.,]` is read as the decimal mark and up to 4 decimals are allowed, so "500.000" becomes 500 and "1.500" becomes 1.5. A check-in of "1.500" against target 2000 gives 0,075% instead of 75%, which flows into the KPI score and the final score. "1.500.000" is rejected only with "Nilai harus berupa angka".
- Confidence: high. Traced isNumber, goalPayload/useCheckin (sent as typed), requests.rs `Decimal::parse`, and the parser itself.
- Fix: in the frontend, treat `^\d{1,3}(\.\d{3})+(,\d{1,4})?$` as grouped thousands (strip dots, comma to dot) before validating and sending, or refuse a dot followed by exactly 3 digits. Show the parsed value under the field.
- Test: vitest on goalPayload and the check-in payload, "1.500" must give "1500" (or a field error), "1,5" must give 1.5.

## Sedang

### 2. Changing a measure's direction keeps the old actual, which then scores as something else
- Where: R/src/domains/performance/infrastructure/postgres_goal_repository.rs:196-208 (update never clears actual/actual_on), R/src/domains/performance/domain/policies.rs:132 (binary counts as done when actual >= 1).
- Scenario: in_progress. A maximize KPI, target 100, has a check-in of 40. The owner or HR edits it to "Selesai atau belum". actual stays 40, so achievement is 100%. The page says "Ya/tidak - belum selesai" (`measureSentence` tests `actual === '1'`) next to "capaian 100%". The set goes back for approval, but the approval snapshot (title, weight, "title: target unit") shows neither direction nor achievement, so a manager can approve it unnoticed. The reverse (binary 1 to maximize 100) silently gives 1%.
- Confidence: high on the data path (manage_goals::update lines 662-514, repository update, measure_achievement).
- Fix: clear actual/actual_on when a measure's direction changes.
- Test: service test, record 40, update direction to binary, expect actual None and achievement 0.

### 3. Calibration "another member already changed it" is never shown; the input just vanishes
- Where: R/resources/js/domains/performance/pages/performance/Calibration.vue:79.
- Scenario: members A and B open the same person. B saves. A saves and gets `Stale`. The redirect brings the new revision, the panel `:key` includes `revision`, so Vue remounts it with a fresh `useForm`. The error lands on the discarded form. A sees B's values, an empty reason and no message, and can easily believe the save went through.
- Confidence: high from Vue keying and Inertia useForm semantics (errors live on the form instance); not run in a browser.
- Fix: key only on cycle and employee and reset the form when revision changes while keeping errors, or render `page.props.errors` outside the keyed component.
- Test: component test that submits, swaps `person.revision`, fires onError and expects the message.

### 4. Reused notification keys: people are not told again (notices dedupe per person and key forever)
- Where: R/src/shared/notifications/mod.rs:30-35 is the dedup. Callers:
  - R/src/domains/performance/application/services/manage_meetings.rs:188: meeting moved A to B to A. The recipient already has key A, so no notice; their last notice says B (and is marked read).
  - same file :388: cancel, re-plan, cancel again gives no second notice. Re-planning a cancelled meeting never notifies at all.
  - run_reviews.rs:29-31 and :212: a new manager who already had any review notice in that cycle (common) is not told about the moved manager review. Only a later cadence reminder may reach them, and none if reviews close first.
  - manage_peers.rs:197: key ends in `held.len()+new.len()`. Propose 1, withdraw, propose another: same key, manager not told.
  - manage_action_items.rs:22: owner or due date A to B to A gives no notice.
  - calibrate_results.rs:32: committee member removed and re-appointed gets no notice.
- Confidence: high; traced `deliver` and each key.
- Fix: put something monotonic in each key (meeting revision, status change count, assignment id, proposal row id, action item change counter).
- Test: move a meeting A, B, A and assert a new unread notice for the counterpart; same shape for the manager change and peer re-proposal.

## Rendah

### 5. Peer limit of 10 can be exceeded by approving a rejected proposal
- Where: manage_peers.rs:243-270 (no count check) against :163-165 (propose counts only non-rejected).
- Scenario: propose 10, manager rejects 3, employee proposes 3 more, manager approves the 3 rejected ones (button is offered for rejected rows). 13 approved.
- Confidence: high. Fix: in `decide`, when approving a Rejected one, count non-rejected and refuse TooMany. Test: that exact sequence.

### 6. Goal edits and check-ins do not serialise against a stage change
- Where: manage_goals.rs:403-406 and :285-296 take only the plan lock and read the cycle unlocked; manage_cycles.rs:217-247 takes only the cycle lock. manage_checkins.rs:94 checks `may_record` before the upload and outside the transaction at :144.
- Scenario: an edit commits while "Buka penilaian" is committing. It reads in_progress and resets an approved plan to draft. After that nobody can submit or approve (takes_goals is false), so that person's final score is empty unless calibration sets one. A check-in with a file can likewise land after reviews opened and change the KPI actual.
- Confidence: high that the locks do not overlap; the window is narrow.
- Fix: take the cycle lock (shared advisory lock for writers, exclusive for advance) and re-check status inside the transaction. Test: concurrent test, or assert that record/update re-read status after locking.

### 7. A new manager is sometimes never asked to review
- Where: run_reviews.rs:182-188 and :190-214; manage_participants.rs:76-90.
- Cases: (a) self weight 0, no peers or subordinates: the only assignment is the manager's; the line is removed (assignment deleted), then a new manager is set, `theirs` is empty and it returns early. (b) the new manager is `incoming` when the line changes: participant.manager_employee_id is updated, nothing is assigned, and follow_line never fires again once they start.
- Confidence: high from code. The spec says an unsent manager review moves to the new manager.
- Fix: decide "was this person reviewed at opening" from the participant, not from surviving assignments; reconcile a missing manager assignment even when the line did not change. Test: both cases.

### 8. Old manager's notices stay unread after a manager change
- Where: manage_goals.rs:178-196 settles only the current manager's key; run_reviews.rs:202 removes the old assignment without settling the old reviewer's notice.
- Scenario: the old manager keeps "Target X menunggu persetujuan Anda" or "Isi penilaian Anda" with nothing behind it.
- Confidence: high. Fix: settle for `before` in follow_line, and settle the removed reviewer when they have nothing else pending. Test: change the manager, assert the old notices are read.

### 9. A former manager can still open the review form, including a self assessment sent after the change
- Where: run_reviews.rs:319-346 (no check that the reviewer is still the participant's manager).
- Scenario: the manager submits their review, the line changes, the employee then sends the self assessment. The former manager opens /performance/my-reviews/{id} and reads it plus the goals. Also works after the cycle is closed, when the assignment never moves. Unlike meetings and feedback, access is not withdrawn.
- Confidence: high on code; exposure is limited to that cycle.
- Fix: return `goals` and `self_assessment` only when `participant.manager_employee_id == Some(reviewer)` (or the cycle is still in review and unsent). Test: exactly that sequence.

### 10. Plan history dates are UTC
- Where: R/src/domains/performance/delivery/http/responses.rs:235 (`review.at.to_string()`); PlanPanel.vue takes `slice(0,10)`.
- Scenario: a WIB user approves at 06:00 on 17 December; history shows 16 December.
- Confidence: high. Fix: `tenancy::date_of(review.at).to_string()`. Test: travel to 23:30 UTC and assert the next day.

### 11. Adding several participants can half-succeed
- Where: R/src/domains/performance/delivery/http/handlers.rs:461-467 (one transaction per person).
- Scenario: the third of five became ineligible since the page loaded: two are added, the user sees only the error and no count.
- Confidence: high. Fix: add all in one transaction. Test: mixed list, assert none added.

### 12. "Penilaian saya" loads every assignment of every past review cycle
- Where: run_reviews.rs:229-247.
- Scenario: each page view fetches and maps all assignments (with their encrypted answers) of every cycle from review onward, just to see whether this person appears. With thousands of rows per cycle this grows every period.
- Confidence: high on the queries; not measured. Fix: one query for the distinct cycle_id by reviewer. Test: a repository test for that query.

## Recorded decision that may be harmful
An unapproved set at review opening leaves no final score at all, not only no KPI part (score_reviews.rs:123-124 with policies.rs `final_score`). The confirm dialog says only "Target yang belum disetujui tidak ikut dinilai", and editing an approved goal just before opening triggers it. Consider a count of affected people in the dialog.

## Anonymity
I tried to derive authorship from what a performance.manage holder, committee member, manager or employee receives: group combining, result snapshot, comment ordering, completion counts, response rates, committee and manager payloads, CSV, audit and outbox entries, old input flashed to the session, and the anonymous and assignment table shapes. I found nothing beyond the limitations the spec already records (subtracting one's own answers, collusion, counts showing participation in a group of one, DB admin). The employee access log does not list performance actions.

## Not examined
- domain/{calibration, checkin, competency, errors, feedback, meeting, repositories}.rs, postgres_competency_repository.rs and ports.rs were not read in full.
- The performance tests (Rust and vitest) were not read, so I did not check which suggested tests partly exist.
- Migration columns were not compared one by one with records.rs.
- No browser check: layout, mobile width, DatePicker behaviour.
- No load measurement. Opening and closing reviews write and query per person in one request and may be slow at thousands of participants; I did not prove a failure.
- LMS and the mobile app are outside this area.