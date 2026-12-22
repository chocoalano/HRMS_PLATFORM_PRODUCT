# Hasil perbaikan batch 5 (absensi, jadwal, kiosk, fondasi)

Laporan agen perbaikan; verifikasi ulang dicatat di laporan akhir.

All 7 findings were real. Each test failed before its fix and passes after. Paths are under `/Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS`.

**1. High, kiosk "auto" direction: confirmed**
- Before: a second tap 10 s later returned `(2,"out")` instead of the first punch `(1,"in")`. A kiosk tap right after a web clock-in returned "out".
- Fix, server only: `src/domains/attendance/application/services/record_punch.rs:124` and `:196` (`just_made`), inside the per-person lock. In auto mode, if the person's last non-rejected punch from any source is within 180 s, that punch is returned and nothing is recorded. This also covers a double tap on the way out, which would otherwise open a session that the next morning's tap closes. Explicit `in`/`out` is unchanged.
- The installed kiosk app needs no change. It shows "Absen masuk tercatat pukul 07:55" from the earlier punch, and a missing `face` (punch made on web or phone) parses fine. A QR code held up is also covered. No Flutter files were touched.
- Same defect on machines: a tap with no stated direction, one minute after a phone or kiosk clock-in, was recorded as a clock-out. Now counted as ignored (`src/domains/attendance/domain/pairing.rs:119-138`).
- Tests: `a_second_tap_moments_later_is_the_same_tap_not_the_way_back`, `a_tap_just_after_clocking_in_on_a_phone_does_not_clock_out` (kiosk_tests), `a_tap_right_after_clocking_in_elsewhere_is_not_a_departure` (pairing_tests).

**2. Kiosk PIN rate limit shared across companies: confirmed**
- Before: the other company's kiosk got 429 instead of 422.
- Fix: `tenant.id` added to the key (`src/domains/attendance/delivery/http/handlers.rs:983`).
- Test: `one_companys_wrong_pins_do_not_count_against_another`.

**3. Connector and dotted time formats: confirmed**
- Before: `([], 1 skipped)` for `%d.%m.%Y %H:%M`, and a file read with the wrong column was never read again (0 instead of 1).
- Fix (`crates/attendance-connector/src/source.rs`): the whole text is parsed first, and a fraction is cut at the last dot only if that fails (`:150-159`). A file with no taps and some skipped lines is not marked as read (`:91`). The database source needed no separate fix.
- Tests: `a_time_format_with_dots_is_read_whole_and_a_fraction_is_still_dropped`, `a_file_nothing_could_be_read_from_is_read_again_once_the_settings_are_right`.

**4. Duplicate notification emails: confirmed**
- Before: 2 emails sent where 1 was expected, with another run simulated by a database trigger.
- Fix: each row is claimed with a conditional update just before sending (`src/shared/notifications/email.rs:108-120`). I used this instead of a time budget because it holds however slow the mail server is. The outbox relay was left alone, as the finding says.
- Test: `a_notice_another_run_has_sent_meanwhile_is_not_sent_again`.

**5. "Salin minggu sebelumnya" reassigns archived shifts: confirmed**
- Before: the archived "Pagi" was copied.
- Fix: `src/domains/attendance/application/services/manage_roster.rs:272-276`.
- Test: `copying_a_week_leaves_out_shifts_archived_since`.

**6. Re-filling after shift hours changed did nothing: confirmed**
- Before: still 08:00–17:00.
- Fix: an entry counts as the same only if shift and hours both match (`manage_roster.rs:147`). In split mode the stale entry of that shift is replaced instead of being refused as an overlap (`:158`).
- Test: `filling_again_after_a_shifts_hours_changed_takes_the_new_ones`.

**7. Retention cutoff on the UTC date: confirmed**
- Before: punches dated 2024-12-14 were kept.
- Fix: `tenancy::today()` in `attendance/application/services/purge_old.rs:76`, and the same defect in `employees/application/services/purge_former.rs:47` (documents and identity numbers of former employees).
- Tests: `how_old_a_punch_is_goes_by_the_companys_day`, `how_long_ago_someone_left_goes_by_the_companys_day`.
- `shared/files/backup.rs` also uses the UTC date. I left it, because folder names and pruning use the same clock.

**Business choices to tell the user**
- The double-tap window is 3 minutes, the same as for machines. Someone who really wants to leave within 3 minutes of arriving must use the kiosk's "choose direction" mode.
- A machine tap ignored this way is not stored. If HR later rejects the phone punch, a log file can be imported again, but a pushed tap is not sent again.
- Re-filling a range that includes an already-worked day, after the shift's hours changed, now refuses the whole fill ("sudah absen"). Before, it silently did nothing.
- The week copy drops archived shifts without saying so.
- A claimed email whose send crashes is retried after 5 minutes instead of 1.

**Left open (not changed)**
- Finding 1's inversion can still happen another way: a second tap more than 3 minutes after clocking out (for example left 16:00, tapped again 17:05) opens an unscheduled session, and the next morning's auto tap closes it within the 18-hour window. Closing this needs a product decision about unscheduled sessions.
- "Salin minggu sebelumnya" still copies last week's hours, not the shift's current hours. Should it take the current ones?

**Deploy notes**
- The connector must be rebuilt and reinstalled on office computers. Files it already marked as read under the old bug stay marked until they change, so `touch` them or export them again.
- A file that yields nothing (header only, or wrong settings) is now re-read every round and logs a warning each time.

**API change:** `POST /api/v1/hrms/kiosk/punches` without `direction`, within 3 minutes of the last punch, answers 201 with that earlier punch in the same shape. The kiosk app is compatible, and ESS does not call this endpoint. I updated the description in `docs/03_API_Specifications/openapi_hrms_core.yaml` and added one bullet to the kiosk spec.

**Gates and tests**
- `cargo test --lib -- domains::attendance:: domains::scheduling:: testing:: shared::`: 362 passed (attendance 177, testing 51, shared 134; scheduling has no tests).
- `cargo test --lib -- domains::employees::tests::retention_tests`: 5 passed.
- `cargo test -p attendance-connector`: 10 passed.
- `npx vitest run resources/js/architecture.test.ts resources/js/shared/components/layout/tour.test.ts`: 113 passed. No frontend file changed, so there was no `vitest related` run.
- Clean: `cargo clippy --all-targets --workspace`, `cargo fmt --all --check`, `npm run types:check`, `npm run check`, `npm run build`.
- No migration was needed, so `NEWEST_MIGRATION` and the dev tenant are unchanged.

**Cleanup proof**
- Databases equal `db_baseline.txt` (empty diff).
- The only role difference is the other project's `esas_t76280019…_aitools`, left as instructed.
- No `storage/app/private/tenants/6f1c2a52-*` folders remain.
- Logs are `f5-*` and `fix5-PROGRESS.md` in the work directory. I stopped no processes and ran no git commands.

A dev server already running may need a restart to pick up these changes: the nodemon watcher I saw lists only SSO-AUTH's own folders.
