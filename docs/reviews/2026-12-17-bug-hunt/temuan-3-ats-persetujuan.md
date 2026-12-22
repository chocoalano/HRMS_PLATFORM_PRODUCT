# Bug hunt: ATS and approvals (read-only)

All findings come from reading code. Nothing was run, and no files were changed. Paths are relative to `/Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS`; `ats/…` means `src/domains/ats/…`.

No kritis findings. 1 tinggi, 4 sedang, 7 rendah.

## TINGGI

### 1. Merging candidates silently drops a pending erasure or consent-withdrawal request
- **Where:** `ats/application/services/manage_candidates.rs:595-660` (`merge`). Also `ats/infrastructure/postgres_candidate_repository.rs:64-66` (`held`), `:292` (`empty_into`), `:359` (`move_consents`), and `manage_retention.rs:319` (`run_due`).
- **Scenario:** Record B has a waiting erasure request. A recruiter merges B into duplicate A, which nothing forbids.
  - Consents, applications and CV move to A, but `ats_data_requests.candidate_id` stays B.
  - B becomes Anonymized, so `holding()` excludes it and the retention run never processes the request.
  - A is not in the `asked` set, so the person's data stays.
  - The request stays "waiting" forever with a blank name, and `cancel_request` on A cannot find it.
  - Consents the request withdrew move to A and can never be restored.
- **Reverse direction:** if A holds the request and B is merged in, B's live applications are attached to someone who asked to be removed.
- **Certainty:** high. I traced every candidate update in `merge`; nothing moves requests.
- **Fix:** refuse the merge while either record has a waiting request. Move the historical request rows to the kept record.
- **Test** (`retention_flow_tests`): record erasure on B, merge B into A, expect a refusal. After `ats:retention`, no waiting request is orphaned.

## SEDANG

### 2. Converting without an accepted offer leaves that application's own offer live
- **Where:** `ats/application/services/convert_candidate.rs:174-300`, where `leave_the_rest` (`:272`) only ends *other* applications. Also `manage_offers.rs:706` and `:747-760` (`respond`).
- **Scenario:** The offer is Sent and HR converts with "without offer" after a verbal yes. The offer stays "Menunggu jawaban".
  - `respond(Accepted)` never checks whether the candidate is already converted. With headcount 2 or more it succeeds after the hire, also via the signature webhook.
  - With headcount 1 it cannot be accepted. It later expires, sends reminders, and counts as "Kedaluwarsa" in the offers report for someone who was hired.
  - A PendingApproval offer stays in the approval inbox.
- **Certainty:** high for the code path. `respond` does not call `barred()`.
- **Fix:** in `run`, withdraw and retract the converted application's live offers, but not an Accepted one (`live()` includes Accepted). Make `respond` refuse when `converted`.
- **Test:** send an offer, convert with `confirm_no_offer`, then expect the offer Withdrawn and accept refused.

### 3. Rejecting or withdrawing one application leaves its future interviews scheduled
- **Where:** `ats/application/services/manage_pipeline.rs:592` (`move_to` to Rejected) and `:677` (`withdraw`). Neither calls `call_off_coming` (`manage_interviews.rs:380`).
- **Scenario:** A candidate withdraws with an interview next week. Interviewers get no cancellation notice. It stays on "Wawancara saya", so they may show up.
- **Contrast:** "Akhiri semuanya" and data requests do cancel them. The spec records nothing that says individual rejection should not.
- **Certainty:** high that they stay. Medium that this is unintended.
- **Fix:** call `call_off_coming` in both paths, under the locks already held.
- **Test:** schedule a future interview, reject, then assert `cancelled_at` is set and the cancel notice exists.

### 4. Editing a candidate corrupts foreign phone numbers whose country code starts with 8
- **Where:** `resources/js/domains/ats/schemas/candidate.ts:13`, with `ats/domain/policies.rs:187-192`.
- **Scenario:** The stored number is digits without `+`, for example `8613800138000`. The edit form sends it back unchanged. `normalize_phone` treats a leading 8 as an Indonesian mobile and saves `628613800138000`.
  - This happens even when only the name was edited.
  - It affects China, Japan, Korea, Vietnam, Hong Kong, Taiwan and others.
  - Duplicate matching and phone search then fail for that person.
- **Certainty:** high. I traced draft, form payload and normalizer.
- **Fix:** prefill with `+${found.phone}`, or an empty string when there is none.
- **Test:** update only the name of a candidate with `+8613800138000`; the phone is unchanged. Add a vitest case for `candidateDraft`.

### 5. Tasks of new hires who have left stay open and "late" forever
- **Where:** `ats/application/services/manage_onboarding.rs:315` (`board`), used by `report_recruitment.rs:195`. Also `manage_onboarding.rs:426` (`mine`).
- **Scenario:** HR terminates a no-show, which is the spec's way to cancel a conversion.
  - Report `late_tasks` and `first_day` still count them, permanently.
  - Owners still see the tasks as late, with no "sudah keluar" marker and no way to dismiss them except completing them.
  - `chase_due` correctly skips them, and the board page hides the late badge.
- **Also:** the doc comment on `board` says departed people are not on it, which is false.
- **Certainty:** high.
- **Fix:** exclude departed employees from `late_tasks`, `first_day` and `mine`.
- **Test:** convert, terminate, move past the due date; the report late count is 0 and `mine` is empty.

## RENDAH

### 6. "Terlambat: …" notices are never settled
- **Where:** `manage_onboarding.rs:610` and `:743`; `src/shared/notifications/mod.rs:131-137`.
- **Scenario:** `settle` covers `key`, `:reminder` and `:overdue`, but not `:late`. The late notice stays unread for the owner and all `ats.manage` holders after the task is done.
- **Certainty:** high.
- **Fix:** also settle `onboarding-task:{id}:late`.
- **Test:** escalate, complete, then assert the notice is read.

### 7. A reassigned task often tells the new owner nothing
- **Where:** `manage_onboarding.rs:104` and `:477`; `postgres_onboarding_repository.rs:280`.
- **Scenario:**
  - The notice key is `onboarding:{conversion}:{person}`, and `deliver` dedupes on it. Giving a second task, or giving one back, to someone already told sends nothing.
  - `assign` also keeps `reminded_on` and `escalated_on`, so the new owner gets no reminder or late notice.
- **Certainty:** high.
- **Fix:** include the task id in the assignment key and reset both dates on reassign.
- **Test:** assign two tasks of one hire to one person one after the other; there are two notices.

### 8. The conversion page shows matching employee records without `employees.view`
- **Where:** `ats/delivery/http/handlers.rs:1752-1753`. The comment states the rule, but no check follows.
- **Scenario:** A custom role with `ats.manage` only sees number, name, matched field and "former" for matching employees. Default roles are not affected.
- **Related:** `convert_candidate.rs:53` and `:363` use a typed NIK for matching even without `employees.sensitive`, so it works as a "does this NIK exist" probe.
- **Certainty:** high.
- **Fix:** gate `matches` on `employees.view`, keeping a boolean so the former-employee confirmation still works. Ignore the NIK without `sensitive`.
- **Test:** that role gets an empty `matches`.

### 9. `complete` is not once-only under concurrency
- **Where:** `postgres_onboarding_repository.rs:23` (`held`, no lock) and `:290`.
- **Scenario:** The owner and HR submit at the same moment. Both read Open, and both write. The audit and event are duplicated, and the first evidence file is orphaned.
- **Certainty:** high by reading; not reproduced.
- **Fix:** update conditionally on `status = open`, or lock the row, and return false when no row changed.
- **Test:** two concurrent completions produce one audit entry.

### 10. A scorecard with a note can be submitted after the candidate's data was removed
- **Where:** `manage_interviews.rs:596` (`submit_scorecard` never calls `person()`).
- **Scenario:** After anonymization the interview is not cancelled, so a direct POST still stores a free-text note. That record is never cleaned again.
- **Certainty:** high for the server path. The UI hides the form for anonymized candidates.
- **Fix:** return Unknown when `person()` is None, and drop the note or refuse for purged records.
- **Test:** anonymize, POST a scorecard, expect 404 and no row.

### 11. Candidate detail and list can disagree on consent validity
- **Where:** `ats/delivery/http/responses.rs:223`.
- **Scenario:** The detail page takes the newest non-withdrawn consent by id. The list takes the longest expiry, and the server rules accept any valid one. A backdated consent recorded after a newer one makes the detail page show "tidak berlaku".
- **Certainty:** high.
- **Fix:** pick the maximum `expires_on` in both.
- **Test:** record a current consent, then an expired backdated one; `consent_covers` stays true.

### 12. The offer submitter can be asked to approve their own offer
- **Where:** `src/domains/approvals/application/services/run_approvals.rs:661` (`remind` passes `None`), and `:234`, `:282`, whose `except` list holds only the subject employee.
- **Scenario:** On an HR turn, a submitter who holds `ats.manage` gets "Menunggu persetujuan Anda" from the reminder job, but `may_decide` refuses them.
- **Certainty:** medium-high. I did not read the whole of `tell_hr`'s recipient filtering.
- **Fix:** add the account of `requested_by_sub` to `except` for offers.
- **Test:** submit, run the remind job, the submitter has no turn notice.

## A recorded decision that I think is harmful
`hired_count` only ever increases. The spec's cancel-a-conversion procedure (terminate or delete the employee) does not free the seat. A headcount-1 requisition stays "Terpenuhi" after a no-show and needs a whole new requisition.

## Not examined
- **ATS backend:** `domain/{events,errors,candidate,onboarding,offer,requisition,sourcing}.rs` and `infrastructure/mappers.rs` were only searched. `postgres_sourcing_repository.rs` was read in part.
- **Other domains:** internals of employees, payroll and organization that ATS calls, beyond `start_incoming`, document add and salary lookup.
- **Frontend pages:** Candidate, Pipeline, Requisition(s), Reports, Retention, TalentPool, OnboardingEmployee, Tasks and Templates pages were not read, or only searched. Application and MyInterviews were read in part.
- **Frontend other:** most components; the pipeline, requisition, report and label schemas; the approval-reports page.
- **Tests:** existing tests were not reviewed, and no runtime or browser check was done.