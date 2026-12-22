Read-only audit done. Nothing was edited, built or run. All findings come from reading the code; none was reproduced at runtime. Paths below are relative to /Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/HRMS unless absolute.

No kritis findings. One tinggi, the rest rendah.

## Tinggi

### 1. Kiosk auto direction: a second tap seconds later clocks the person out, and in/out stays inverted on later days
`src/domains/attendance/application/services/record_punch.rs:131-136`, `.../application/services/kiosk_punch.rs:76`

Scenario:
- A shift is 08:00-17:00. At 07:55 the person taps in, then taps again (unsure it registered). The new Idempotency-Key makes it a new punch. A session is open, so auto records a clock-out.
- With QR this is easy. `/Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/MOBILE-APPS/kiosk_mobile/lib/app/modules/kiosk/controllers/kiosk_controller.dart` restarts the scanner in `reset()` after the result screen (`_resetIn` near :250, `_onCode` :130). A code still held up fires again. The client defaults to auto and has no per-person cooldown.
- At 17:05 no session is open. The shift entry is already worked, so this becomes a new unscheduled clock-in (`domain/day.rs` `target_for_in`).
- That session stays open 18 h (`day.rs:15`). Next day's 07:55 arrival is therefore recorded as its clock-out, and that day's shift shows Absent. The pattern repeats until someone corrects it.

Sure: high. I traced `record` -> `still_open` -> `target_for_in` -> `evaluate`. Nothing in the server path has a minimum gap. Only machine taps are debounced (`domain/pairing.rs:17`, 180 s). The kiosk spec (`docs/superpowers/specs/2026-12-15-kiosk-dan-verifikasi-wajah-design.md:50`) promises the same "absen ganda" protection as the browser, and auto mode cannot give it.

Fix: inside the per-person lock, when `auto_direction` is set and the person's last non-rejected punch is under `DEBOUNCE_SECONDS` old, return that punch (or refuse) instead of recording the opposite direction. Leave explicit `in`/`out` as it is.

Test (`src/domains/attendance/tests/kiosk_tests.rs`): two taps with no direction, different keys, 10 s apart. Expect one punch. Then a tap at 17:05 is `out`.

## Rendah

### 2. Kiosk per-PIN rate limit is shared across companies
`src/domains/attendance/delivery/http/handlers.rs:983`

The key is `kiosk-id:{kiosk.id}:{fingerprint(pin)}` with no tenant id. Kiosk ids restart at 1 in each tenant database, and the rate limiter is central. Tenant A's kiosk 1 and tenant B's kiosk 1 share one 10/min bucket for the same PIN, so one company can get the other's PIN tap refused with 429.

Sure: high. The neighbouring `kiosk:` limiter (:930) does include `tenant.id`.

Fix: add `tenant.id` to the key.

Test: exhaust the bucket for PIN 4321 in one tenant, then the same PIN on the other tenant's kiosk 1 still gets 201.

### 3. Connector drops every line when the time format uses dots, and never re-reads the file
`crates/attendance-connector/src/source.rs:148` (and :80-89)

`moment()` cuts the text at the first `.` to strip database fractions, before applying `time_format`. With `time_format = "%d.%m.%Y %H:%M"`, `17.12.2026 08:00` becomes `17`, so every line is skipped with only a warning. The file's version is then noted (:89), so fixing the config does not re-read it until the file changes. A wrong `pin_column` or `time_column` has the same "noted anyway" effect.

Sure: high on the parsing path. The connector tests were not read beyond their names and the cursor assertion.

Fix: parse the whole text with the format first and strip a fraction only as a fallback. Do not set the note when the file yielded no taps and some lines were skipped.

Test: `read_lines` with that format returns one tap. A file with every line skipped is read again on the next round.

### 4. Notification emails can be sent twice when a batch runs past 5 minutes
`src/shared/notifications/email.rs:77` (lock), `:19` (BATCH 100), `:277` (`every_minute`)

`send_for` loads up to 100 queued rows and sends them one at a time under a 5-minute cache lock. Scheduled tasks overlap by default (laravel-rust 0.1.6 `scheduling.md`, "Preventing overlap"). With SMTP at more than about 3 s per message, the lock expires mid-batch. The next run takes it, reads the rows still `queued`, and both runs send them; run 1 never re-checks a row's status.

Sure: medium-high on the code path. It depends on a slow mail server. The outbox relay has the same shape (`events/relay.rs:73`, 10 s timeout x 100), but it is at-least-once with an idempotency key and stops at the first failure, so I am not counting it.

Fix: stop the loop before the lock's lifetime (a time budget of about 4 minutes), or claim each row with a conditional update before sending.

Test: with a mail fake, run `send_for` while the clock moves past the budget. It stops early and the remaining rows stay queued.

### 5. "Salin minggu sebelumnya" assigns archived shifts again
`src/domains/attendance/application/services/manage_roster.rs:249-290` (`add: Some(entry.shift_id.zip(entry.hours))`)

`fill` refuses archived shifts (:110), but `copy_week` never checks. The archive dialog says "Shift tidak bisa dipasang lagi" (`resources/js/domains/attendance/components/ShiftsPanel.vue`, ConfirmDialog near :171).

Sure: high. `add_entry` in the repository inserts without checking either.

Fix: skip entries whose shift is archived.

Test (roster tests): archive a shift used last week, copy, and expect no entry with it.

### 6. Re-filling a day with a shift whose hours changed does nothing but reports success
`src/domains/attendance/application/services/manage_roster.rs:143-163`

"Same" is matched on `shift_id` only, so `add` is None and the old hours remain. HR edits shift P from 08:00 to 09:00, fills next week with P again, sees the success message, and the roster still says 08:00. The fill card says existing schedules on the day are replaced.

Sure: high on behaviour. Keeping old hours on days nobody re-fills looks intentional; an explicit re-fill is the gap.

Fix: treat an entry as the same only when both `shift_id` and hours match; otherwise remove and add. The worked-day refusal still applies.

Test: fill, edit the shift's hours, fill again, and expect the new hours.

### 7. Punch retention cutoff uses the UTC date
`src/domains/attendance/application/services/purge_old.rs:76`

It uses `laravel::now().date()` instead of `tenancy::today()`, against the project rule. Zones east of UTC delete one day late, never early, so the impact is negligible.

Sure: high.

Fix: use `tenancy::today()`.

Test: with the clock at 20:00 UTC, a punch dated exactly at the local cutoff is handled by the local date.

## Checked and found sound (by reading)
- Machine API signature, time window and dedup; `/iclock` admission by serial and network (by design).
- Kiosk token and code handling, and tenant resolution for both.
- Bearer audience check, workspace and branch limiting, selfie and evidence authorization.
- Float inputs reject NaN/inf.
- Vault read limit (20 MiB) is enough for every vault upload limit (5 MB or less).
- Offline punch queue: owner and tenant scoping, `client_key` dedup.
- Connector buffer and backoff.
- No `v-html` in `resources/js`.

## Not examined, or only partly
- `responses.rs` and parts of `handlers.rs` (approvals, roster, swaps, reports): only sampled for data exposure.
- `domain/log_mapping.rs`, `domain/calendar.rs`, `schemas/logMapping.ts`.
- `shared/files/pdf.rs` and `spreadsheet.rs`: only partly.
- Vue: the setup, reports, approvals and swaps pages; the sites, machines, kiosks, faces, holidays and machine-log panels; `shared/components/ui`; the Notifications page.
- Connector tests.
- Mobile apps, outside my area: only the kiosk tap controller and API client.
- LMS file storage, which does not use the vault: not my area.
