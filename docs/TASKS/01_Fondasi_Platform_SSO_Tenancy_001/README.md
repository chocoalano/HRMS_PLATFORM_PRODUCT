# Task 001 — Fondasi Platform SSO dan Tenancy

**Status:** `PARTIAL_RUNTIME`  
**Fase:** P0  
**Owner:** Platform Engineering + SSO-AUTH  
**Dependensi:** SSO-AUTH tenant registry, `sso-sas`, PostgreSQL, worker provisioning

## Architecture placement

- Backend owner: `src/shared/auth`, `src/shared/tenancy`, `src/shared/database`, `src/shared/events`, `src/shared/audit`.
- Frontend owner: `resources/js/shared/layout`, `resources/js/shared/types`, `resources/js/shared/api`, dan workspace/auth composables.
- Domain code tidak boleh membuat ulang identity, tenant registry, atau provisioning.

## Fondasi

- SSO-AUTH menjadi source of truth untuk identity, `sub`, membership, tenant, app activation, app-access, provisioning, session revocation, dan runtime database role.
- HRMS memakai authorization code + PKCE melalui `sso-sas`; tidak ada login/password lokal.
- Tenant aktif selalu berasal dari `Sso::tenants()` dan disimpan sebagai workspace session yang tervalidasi. Tidak boleh berasal dari URL/header/body.
- Satu database PostgreSQL per tenant, schema `hrms`, role runtime per tenant/app, `tenant_identity` marker, `NOLOGIN` saat tenant/app suspended.
- Central connection berisi user mirror, tenant mirror, session, cache, queue, dan framework tables. Domain query wajib berada dalam `tenancy::run`/scoped connection.

## Masterdata

- `users`: `sub`, email verified, suspended/deleted state.
- `tenants`: mirror `sso_tenant_id`, database name, status.
- `tenant_users`: observasi membership, bukan authorization authority.
- `tenancy.tenant_identity`: immutable tenant UUID (`tenant_id`), dibuat dan dimiliki platform.
- Provisioning metadata (di SSO-AUTH): status tenant `requested → provisioning → active/failed`, `suspended`; status aplikasi `provisioning/active/failed/disabled`; riwayat migration di tabel `migrations` tiap schema tenant.
- Configuration: `TENANCY_PREFIX`, `TENANCY_SHARED_PASSWORD`, SSL mode, central/tenant database URL.

## Logika bisnis

1. Platform worker membuat database, owner role, schema `core`/`hrms`, runtime role, privilege, migration, marker, lalu smoke test.
2. Provisioning menggunakan lock per tenant, aman diulang, dan tidak menghapus hasil yang sudah berhasil.
3. Tenant belum siap menjawab `503`; tidak ada fallback ke tenant/database lain.
4. Suspended/disabled/revoked account menutup akses sesuai event/TTL; account deleted melepas employee link dan menganonimkan user central tanpa menghapus histori HR.
5. Runtime role tidak memiliki `CREATEDB`, `CREATEROLE`, `ALTER ROLE`, atau akses schema aplikasi lain.
6. Tidak ada transaksi lintas database. Central/tenant operation memakai idempotency, queue, retry, dan reconciliation.

## Integrasi & pelaporan

- SSO endpoints: `/oauth/authorize`, `/api/oauth/token`, `/api/oauth/userinfo`, `/api/oauth/revoke`, backchannel logout, dan account events.
- Halaman memakai sesi web `sso-sas`. API bearer baru `GET /api/v1/hrms/context`: token opaque divalidasi lewat userinfo, dengan server-derived tenant scope dan `X-Correlation-ID`. Endpoint yang menulis (dengan `Idempotency-Key`) masih target.
- Operational commands: `tenants:migration-status`, `tenants:connections`, `tenants:provision`, `tenants:activate`, `tenants:adopt`, `tenants:migrate`, `tenants:suspend`, `tenants:resume`, `tenants:backup`, `tenants:restore`, `tenants:audit-privileges`, `tenants:rotate-shared-password`.
- Reports: provisioning status, failed step, riwayat migration, privilege audit, connection budget, suspended tenant, revoked session, dan queue/DLQ.
- Audit: actor `sub`, tenant, action, object, correlation/causation ID, before/after hash/value policy.

## Goals penerapan

- 100% request domain memiliki tenant context yang tervalidasi.
- Tenant A tidak dapat membaca/menulis database/schema tenant B pada isolation test.
- Provisioning retryable dan satu tenant gagal tidak menghentikan tenant lain.
- `cargo test`, tenant isolation, marker mismatch, revoked access, dan real SSO staging evidence tersedia.
- Production gate: PostgreSQL khusus, SCRAM/TLS, secret manager, backup restore rehearsal, monitoring, support SLA, dan no-go jika failover/load belum diuji.

## Dokumentasi penggunaan

### Operator platform

1. Aktifkan app `hrms` pada tenant SSO-AUTH.
2. Jalankan provisioning dan pantau step/status.
3. Jalankan privilege audit dan smoke test.
4. Untuk suspend, gunakan status platform; jangan mematikan database manual.
5. Untuk password rotation, masuk maintenance mode, rotasi role, restart web/worker/scheduler, lalu audit ulang.

### Developer HRMS

1. Baca tenant dari workspace/session yang sudah diverifikasi.
2. Bungkus semua domain access dengan scoped tenancy.
3. Jangan memakai request tenant ID sebagai authority.
4. Propagate tenant context ke job/task dan gunakan central cache/queue.

### Troubleshooting

- `503 tenant not ready`: cek provisioning step/error dan worker.
- marker mismatch: hentikan koneksi, jangan mengubah marker sembarangan, verifikasi database restore.
- `403`: cek SSO membership/app access dan permission HRMS.
- koneksi habis: jalankan `tenants:connections` di SSO-AUTH (pool per tenant terhadap `max_connections`).


## Status di HRMS (2026-12-13)

Yang menjadi bagian HRMS sudah dikerjakan. Status tetap `PARTIAL_RUNTIME` karena bukti dan kebutuhan di bawah belum ada.

### Bukti penerimaan

| Goal | Bukti (`cargo test`) |
|---|---|
| Request domain punya tenant tervalidasi | `every_data_route_resolves_the_tenant_behind_a_verified_sign_in` |
| Tenant A tidak menyentuh data tenant B | `shared/tenancy/tests/isolation_tests.rs` |
| Database bukan milik tenant ditolak | `a_database_that_is_not_the_tenants_is_refused` |
| Database belum siap atau tertinggal menjawab `503` | `a_tenant_without_a_database_is_refused`, `a_database_behind_the_latest_migration_is_not_ready` |
| Audit tidak bisa diubah dan menyebut pelaku serta request | `shared/audit/tests/trail_tests.rs` |
| Produksi wajib TLS terverifikasi | `a_production_deployment_must_verify_the_database_certificate`, `the_application_does_not_start_like_that` |
| Audit menyimpan sidik before/after tanpa nilai | `domains/employees/tests/audit_tests.rs` |
| Event outbox sampai ke penerima: bertanda tangan, berurutan, dicoba lagi, disisihkan | `shared/events/tests/relay_tests.rs` |
| API bearer hanya menjawab token yang diakui platform, untuk satu organisasi | `shared/tenancy/tests/context_api_tests.rs` |
| Halaman punya state pending, kosong, error, dan tanpa izin | `domains/employees/pages/pages.test.ts`, `domains/analytics/pages/Dashboard.test.ts`, `shared/lib/app-pages.test.ts` (`npm test`) |
| Riwayat migration dan anggaran koneksi | SSO-AUTH `tests/tenant_reports.rs` |

### Matriks permission

| Permission | `employee` | `hr_officer` | `hr_manager` |
|---|:---:|:---:|:---:|
| `self.view`, `self.update` | ya | | |
| `employees.view`, `.create`, `.update`, `.import`, `.export` | | ya | ya |
| `employees.delete` | | | ya |
| `employees.invite`, `permissions.manage` | | | |
| `employees.sensitive` | | | |

`employees.invite` dan `permissions.manage` datang dari peran admin platform atau pemberian eksplisit; `employees.sensitive` hanya dari pemberian eksplisit.

### Migration dan rollback

Setelah ada berkas baru di `database/tenant/`, SSO-AUTH dibangun ulang (migration dikompilasi ke dalamnya), lalu operator menjalankan `cargo run -- tenants:migrate [SLUG]` dari sana; sampai itu dilakukan tenant menjawab `503`. Migration hanya maju: berkas yang sudah dijalankan tidak diubah, dan pembatalan `2026_12_12_100000_make_audit_events_append_only.rs` berarti migration baru yang menghapus kedua trigger dan kolomnya.

### Webhook event

Operator mengisi `HRMS_WEBHOOK_URL` (https di produksi) dan `HRMS_WEBHOOK_SECRET` (24 karakter atau lebih), lalu menjalankan scheduler (`schedule:work`; sudah termasuk di `npm run dev`). `outbox:relay` mengirim sekarang juga; `outbox:status` menyebut per organisasi yang menunggu, yang tertahan beserta sebabnya, dan yang disisihkan (gagal bila ada yang disisihkan atau tidak terbaca); `outbox:retry` mengantrekan lagi event yang disisihkan.

Tiap event dikirim sebagai `POST` JSON: `event_id`, `name`, `tenant_id`, `subject`, `occurred_at`, `correlation_id`, `actor_sub`, `payload`. Header: `x-hrms-event`, `x-hrms-timestamp` (detik Unix), `x-hrms-signature` (`sha256=` HMAC-SHA256 dari `<timestamp>.<body>` dengan secret itu), `idempotency-key` (= `event_id`), `x-correlation-id`. Penerima memverifikasi tanda tangan, menolak timestamp yang terlalu lama, menjawab 2xx bila diterima, dan mengabaikan `event_id` yang sudah pernah diproses. Pengalihan (3xx) dianggap gagal.

### API untuk sistem lain

`GET /api/v1/hrms/context` dengan `Authorization: Bearer <access token>` dari SSO-AUTH yang diterbitkan untuk client HRMS. Jawaban: `sub`, `tenant` (`public_id`, `name`), `app_role`, `permissions`. Error berbentuk `{error:{code,message},correlation_id}`: `401 unauthenticated`, `403 no_tenant` / `forbidden`, `409 multiple_tenants`, `503 platform_unavailable` / `tenant_not_ready`, dan `429` bila lebih dari 60 panggilan per menit.

### Belum ada

- Endpoint API selain `/context`.
- Bukti SSO nyata di staging, secret manager, latihan restore backup, dan uji beban.
- Provisioning, perintah operasional, dan laporan berada di SSO-AUTH, bukan di repositori ini.

### Perbaikan hasil audit (2026-12-14)

- Akun yang dihapus platform tetap dianonimkan walau salah satu tenant gagal; errornya dikembalikan agar platform mengirim ulang.
- Tenant yang belum menerima migrasi terbaru (`NEWEST_MIGRATION` di `shared/tenancy/runtime.rs`) menjawab `503`.
- `tenants:backup` di SSO-AUTH melanjutkan ke tenant berikutnya bila satu gagal, lalu keluar dengan kode gagal.

## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [x] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [x] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [x] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [x] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [x] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [x] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [x] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
