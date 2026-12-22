LMS bug hunt. All read-only: nothing edited, no cargo/npm, no database writes. Every finding comes from tracing code; none was reproduced by running it.

I found no kritis or tinggi defects. In the paths I traced, the answer key does not reach learners, file and certificate access is scoped, attempts are locked, and queries filter by tenant. Paths below are under `/Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS/`.

## Sedang

**S1. A short certificate validity makes the course reassign itself the day after every completion**
- Where: `src/domains/lms/domain/policies.rs:69` (`settings`) and `:283` (`renewal_due`); `application/services/chase_learning.rs:68` (`renew_one`).
- Scenario: validity is 1 month and `renew_days` stays at the default 30. A certificate issued 17 Dec expires 17 Jan, so the renewal window opens 18 Dec. The next `lms:daily` creates round 2. Finishing it creates round 3 the next day, and so on. Validity 6 months with `renew_days` 180 behaves the same. Both values pass validation and the UI allows them. Each round sends a bell and lowers completion figures, since reports use the latest round.
- Sure: high. Traced settings, `certify::issue`, `to_renew`, `renew_one`.
- Fix: in `policies::settings`, when `validity_months` is set, require `renew_days < validity_months * 28` (or a clear fraction of it). The default 30 then needs validity of at least 2 months, or must be lowered for 1 month. In `renew_one`, also skip if today is within a few days of `issued_on`, to protect rows already saved.
- Test: policy test that (1 month, 30 days) is refused. Service test: complete, run `lms:daily` the next day, expect no round 2.

**S2. The quiz timer is stale after browser Back, so answers are rejected and the attempt scores 0**
- Where: `resources/js/domains/lms/composables/useQuizSitting.ts:65`.
- Scenario: a learner starts a 10-minute quiz, goes to "Materi kursus", and presses Back after 7 minutes. Inertia restores the page props from history without asking the server (checked `@inertiajs/core` `handlePopstateEvent`). The timer restarts from the old `remaining_seconds`, showing about 10 minutes when 3 are left. After the real deadline plus 10 s, submit returns TimeUp.
- Sure: high on the mechanism, not tried in a browser. Losing the chosen answers on leaving is a recorded limit. The wrong clock is not.
- Fix: on mount with a running attempt, `router.reload({ only: ['quiz'] })`. Watch `[running.id, remaining_seconds]` to reset the clock, clearing `chosen` only when the id changes.
- Test: vitest with fake timers: mount with stale remaining, expect a reload, then the clock follows the new value.

**S3. Learning reports (page and all six CSVs) fail for good past 65,534 enrolments**
- Where: `application/services/report_learning.rs:194` and `:201`; `postgres_enrollment_repository.rs:215`; `postgres_quiz_repository.rs:204`.
- Scenario: company scope passes every non-cancelled enrolment id, all rounds included, into `is_in`. The framework emits one bind parameter per id (checked `compile.rs`), and sqlx-postgres refuses more than 65,535 parameters (checked `executor.rs`). About 3,000 employees with 22 courses each reaches it.
- Sure: high on the cap and the path, not run.
- Fix: chunk the ids (e.g. 10,000 per query) in `progress`, `attempts` and `of_enrollments`, or filter progress and attempts by tenant and join in memory.
- Test: repository test calling `progress`, `attempts` and `of_enrollments` with 70,000 ids and expecting `Ok`.

## Rendah

**R1. Cancelling while the learner finishes leaves the enrolment both cancelled and completed, or stuck**
- Where: `assign_courses.rs:391` (`cancel` takes only the course lock); `study.rs:264` (`complete_if_done` runs under the study lock); `postgres_enrollment_repository.rs:207` (`complete` does not filter `cancelled_on`).
- Scenario A: the two run together. `complete_if_done` reads before the cancel commits, then its UPDATE proceeds anyway. The result is cancelled, completed and certified.
- Scenario B: the cancel commits after `own()` in `take_quiz::submit`. The attempt closes as passed but completion is refused. After reinstatement every lesson is done and the quiz passed, but nothing calls completion: start answers "sudah Anda lulusi". The learner can never finish.
- Sure: medium-high (lock order traced; narrow window).
- Fix: `cancel` also takes `lock_study`. `complete` adds `cancelled_on IS NULL` and returns whether it changed, and no certificate is issued if it did not. Call `complete_if_done` on reinstate.
- Test: `complete` on a cancelled row changes nothing; reinstating a row with all lessons done and quiz passed completes it.

**R2. Lesson edits use a row read before the lock, which can point a lesson at a deleted file**
- Where: `manage_content.rs:326` (`lesson_of_draft`), used at `:355` and `:394`; also `:280`.
- Scenario: admin A replaces a file while admin B saves the same lesson's title. B reads the old lesson, waits on the lock, then writes the old `file_path` back. A's `release` may already have deleted that file, so learners get 404 after publish. Two concurrent replacements orphan a file. Adding a lesson while the chapter is being removed leaves a lesson with no chapter, which counts in `total`, so progress never reaches N/N.
- Sure: medium-high on the code; needs two admins or tabs at once.
- Fix: re-read the lesson or chapter after `editable` has taken the lock.
- Test: hard to make deterministic through HTTP. Use a port double that changes the lesson during `lock`, and assert the saved file path is the new one.

**R3. The quiz clock freezes after a failed send**
- Where: `useQuizSitting.ts:29-32`. `send()` calls `stop()` and nothing restarts the timer.
- Scenario: the network drops at submit. The clock stays at, say, 4:00 with no auto-submit while server time runs out.
- Sure: high for the code path.
- Fix: in `onFinish`, if the same attempt is still running, restart the interval from `ends`.
- Test: vitest: the mocked post finishes without new props, and the clock still ticks.

**R4. Reading a PDF in the page stops counting study time after 5 minutes**
- Where: `composables/useHeartbeat.ts:27`; `components/PdfPreview.vue:56`.
- Scenario: scrolling and clicks inside the iframe never reach the parent `window`, so an active reader counts as idle.
- Sure: medium-high (browser event rules, not tried).
- Fix: treat a focused preview iframe on a visible page as present, with its own longer cap such as 15 minutes.
- Test: vitest: with `document.activeElement` an iframe and fake time past 5 minutes, a beat is still sent.

**R5. Someone assigned again after a cancel gets no bell**
- Where: `assign_courses.rs:111`; `src/shared/notifications/mod.rs:30`.
- Scenario: the reinstated row keeps the key `lms:assigned:{course}:{person}:{round}`, and `deliver` silently skips a key already used. The new due date is never announced. The due-soon and overdue keys collide the same way when the due date is unchanged.
- Sure: high.
- Fix: add `assigned_on`, or a reinstatement counter, to the key.
- Test: assign, cancel, move the clock a day, assign again, expect two notices.

**R6. ODP files with macros are accepted, although the spec and error message say "tanpa makro"**
- Where: `infrastructure/lesson_shelf.rs:59`. Only PPTX is checked for `ppt/vbaProject.bin`; ODP is checked for its `mimetype` only.
- Sure: high on the code. The uploader is L&D, so the risk is limited.
- Fix: refuse ODP entries under `Basic/` or `Scripts/`. First check that a macro-free LibreOffice export has no `Basic/` folder; I did not verify that.
- Test: zip with the ODP mimetype plus `Basic/Standard/Module1.xml` is refused.

**R7. A departed employee who never opened a course shows "Sedang berjalan" in the training evidence**
- Where: `report_learning.rs:357`; `delivery/http/responses.rs:337`.
- Scenario: any "overdue" person who has left is rewritten to `in_progress`, even with no lesson opened. This is wrong in an audit CSV. The report also tests `!here()` while the editor tests `has_left`.
- Sure: high.
- Fix: compute `standing` with `due_on = None` for people who are not here, giving `not_started` or `in_progress` by the facts.
- Test: a departed, never-opened, past-due row reads "Belum mulai".

**R8. The daily job's work only grows**
- Where: `chase_learning.rs` `remind` and `renew`.
- Scenario: every unfinished enrolment with a due date gets its own transaction and lock every day, even after escalation. Each due certificate of a departed employee loads all employees every day.
- Sure: high on the code, impact not measured.
- Fix: skip rows that are neither near nor newly late before opening a transaction; load people once per run.
- Test: a second run over escalated rows opens no study lock (port double).

## Recorded decision that I think is harmful (your call)
Nobody can ever be moved to a newer version. Cancel then assign reinstates the old version (recorded). Completed people cannot be assigned again at all ("Semua karyawan itu sudah ditugasi"). So if a published quiz has a wrong key, enrolled learners stay on it forever, and only extra attempts can be granted. A revised SOP also cannot be required again from those who finished, unless the certificate has a validity period. Suggested: an explicit "tugaskan ulang ke versi terbaru" action that creates round + 1.

## Not examined or not verified
- No runtime or browser check of any finding.
- I did not run or read the body of most LMS tests, `lms.test.ts`, `repository_tests.rs` or `policy_tests.rs`.
- Frontend files not read: `Courses.vue`, `ChapterDialog.vue`, the body of `LessonContent` media behaviour in real browsers, navigation entries and Inertia page shims.
- Shared code only spot-checked: `tenancy::run` middleware wiring, permission holder lookup for branch-limited users, email delivery, outbox and webhook consumers, the upload body-limit ordering, backup and retention of lesson files, account deletion effects on certificates.
- Possible but unmeasured: publishing or adding a rule that enrols thousands of people runs about 5 queries per person inside a web request with a 30 s timeout. It could time out; worth a load test.
- Certificate PDF layout with very long all-caps titles was not rendered.
