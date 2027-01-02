# Runbook staging dan produksi

Untuk yang memasang dan merawat HRMS. Server, domain, sertifikat TLS, dan akun penyedia disediakan pemilik. Operasi database tenant dijelaskan lengkap di `SSO-AUTH/docs/tenancy-operations.md`; penanganan insiden di `SSO-AUTH/docs/sso-incidents.md`.

## 1. Yang dijalankan

| Bagian | Binary | Proses |
|---|---|---|
| Platform SSO (`SSO-AUTH`) | `example-app` | web, `queue:work --queue=provisioning,default`, `schedule:work` |
| HRMS (`HRMS`) | `hrms` | web, `queue:work`, `schedule:work` |
| PostgreSQL | | database pusat SSO, database pusat HRMS, satu database per tenant |
| Proxy HTTPS | | meneruskan ke kedua web, masing-masing dengan domain sendiri |

Jalankan setiap proses di bawah process manager (systemd atau container) supaya hidup lagi bila mati. **`schedule:work` wajib di kedua aplikasi.** Tanpa itu penyiapan tenant, cadangan, jatah cuti, pengingat, dan retensi tidak jalan. Jam jadwal memakai UTC.

HTTPS wajib: tanpa itu browser menolak lokasi (absen), kamera (selfie), dan antrean absen offline.

## 2. Membangun

Kedua folder harus berdampingan: HRMS memakai paket `../SSO-AUTH/packages/sso-sas`, dan platform mengompilasi migrasi tenant dari `../HRMS/database/tenant/`.

```sh
# di SSO-AUTH, lalu di HRMS
npm ci && npm run build
cargo build --release
```

Bila memakai SSR di platform, pakai `npm run build:ssr` dan `INERTIA_SSR=true`.

Yang dibawa ke server untuk tiap aplikasi: binary dari `target/release/`, folder `public/`, `resources/views/`, `storage/`, dan `bootstrap/ssr/` bila SSR. Jalankan dari folder itu, atau isi `APP_BASE_PATH`. `storage/` berisi unggahan: taruh di disk yang tidak ikut terhapus saat deploy.

## 3. Konfigurasi

Daftar lengkap ada di `.env.example` tiap aplikasi. Di produksi, yang berikut harus diisi atau diperiksa.

### Kedua aplikasi

| Variabel | Isi |
|---|---|
| `APP_ENV` | `production` |
| `APP_DEBUG` | `false`. Bila `true`, halaman galat membuka rincian permintaan ke siapa saja. |
| `APP_KEY` | Buat dengan `key:generate --show`, beda per aplikasi dan per lingkungan. |
| `APP_URL` | Alamat `https://` publik. |
| `DATABASE_URL` | Database pusat aplikasi itu. |
| `SERVER_HOST`, `SERVER_PORT` | Bawaan `127.0.0.1:8000`. HRMS dan platform perlu port berbeda bila satu server. |
| `TRUSTED_PROXIES` | Alamat proxy atau load balancer, dipisah koma. |
| `CLIENT_IP_HEADER` | Opsional. Header tempat proksi menaruh alamat klien bila bukan `X-Forwarded-For`, mis. `CF-Connecting-IP` di Cloudflare. Dibaca hanya bila yang menyambung ada di `TRUSTED_PROXIES`. |
| `TENANCY_PREFIX` | Sama di kedua aplikasi, beda per lingkungan. Jangan diubah setelah ada tenant. |
| `TENANCY_SHARED_PASSWORD` | Sama di kedua aplikasi, 24 karakter atau lebih. |
| `MAIL_*` | Pengirim email sungguhan. |

**`APP_KEY` yang hilang tidak bisa diganti.** Di HRMS ia mengunci NIK, rekening, dan seluruh berkas unggahan; di platform ia mengunci cadangan database. Simpan salinannya di secret manager, terpisah dari server dan cadangan. Saat diganti, pindahkan kunci lama ke `APP_PREVIOUS_KEYS`.

### Platform (`SSO-AUTH`)

| Variabel | Isi |
|---|---|
| `TENANCY_ADMIN_URL` | User PostgreSQL dengan `CREATEDB` dan `CREATEROLE`, bukan superuser, terpisah dari user runtime. |
| `TENANCY_BACKUP_PATH` | Folder cadangan database, di volume lain. |
| `MFA_REQUIRED_FOR_ADMINS` | Disarankan `true`. |
| `APP_ACCESS_DAILY_LIMIT`, `BILLING_PAYMENTS_ENABLED`, `PAYMENT_PROVIDER`, `MIDTRANS_*` | Sesuai keputusan penagihan. |

### HRMS

| Variabel | Isi |
|---|---|
| `TENANCY_DB_HOST`, `TENANCY_DB_PORT` | Server database tenant. |
| `TENANCY_DB_SSLMODE` | `verify-full`. |
| `TENANCY_POOL_MAX`, `TENANCY_POOL_LIMIT`, `TENANCY_CONNECTION_BUDGET` | Anggaran koneksi satu proses: `TENANCY_CONNECTION_BUDGET` (bawaan 60) membatasi jumlah pool yang dipertahankan menjadi anggaran dibagi `TENANCY_POOL_MAX` (bawaan 3, jadi 20 pool). Jumlah semua proses (web, antrean, penjadwal) dan semua aplikasi harus di bawah `max_connections` server; periksa dengan `tenants:connections` di platform. |
| `TENANCY_ACQUIRE_TIMEOUT` | Detik menunggu koneksi tenant (termasuk membukanya) sebelum dijawab 503 (bawaan 10). Server yang sibuk dicoba sekali lagi setelah 250 md dan pool tidak dibuang; jawabannya 503 "Server sedang sibuk" (API: `tenant_busy`), berbeda dari "Organisasi sedang disiapkan" (`tenant_not_ready`). |
| `SSO_SAS_URL`, `SSO_SAS_CLIENT_ID`, `SSO_SAS_CLIENT_SECRET`, `SSO_SAS_HOME`, `SSO_SAS_LOGOUT_REDIRECT` | Dari pendaftaran client (bagian 4). |
| `HRMS_FILES_BACKUP_PATH` | Cadangan berkas, di volume lain. |
| `HRMS_WEBHOOK_URL`, `HRMS_WEBHOOK_SECRET` | Hanya bila ada sistem lain yang menerima kejadian. |
| `HRMS_ESIGN_WEBHOOK_SECRET` | Lihat peringatan tanda tangan di bagian 7. |

Di PostgreSQL, pakai autentikasi kata sandi di `pg_hba.conf`. Dengan `trust`, kata sandi role tenant tidak diperiksa.

## 4. Pemasangan pertama

1. Buat database pusat platform dan database pusat HRMS.
2. Platform: `./example-app migrate --force`, lalu jalankan web, worker, dan scheduler.
3. Daftarkan HRMS sebagai client. `client_id` dan `client_secret` hanya tampil sekali.

   ```sh
   ./example-app sso:client "HRMS" --app hrms \
     --redirect https://hrms.contoh.id/auth/sso-sas/callback \
     --logout-redirect https://hrms.contoh.id/ \
     --launch-url https://hrms.contoh.id/ \
     --backchannel-logout https://hrms.contoh.id/api/sso-sas/backchannel-logout \
     --events-url https://hrms.contoh.id/api/sso-sas/events
   ```

4. HRMS: `./hrms migrate --force`, lalu jalankan web, worker, dan scheduler.
5. Buat akun operator, verifikasi emailnya, lalu `./example-app admins:grant <email>`.
6. Untuk tiap tenant: `./example-app tenants:activate <slug> hrms`, lalu `./example-app tenants:migration-status <slug>` harus tanpa yang tertunda.

## 5. Memperbarui versi

Migrasi tenant ikut di binary **platform**, sedangkan HRMS menolak tenant yang belum dimigrasi (503 "Organisasi sedang disiapkan"). Karena itu urutannya:

1. Cadangkan: `./example-app tenants:backup`, `./hrms files:backup`, dan `pg_dump` database pusat HRMS.
2. Bangun kedua aplikasi.
3. Hentikan HRMS (web, worker, scheduler).
4. Ganti binary platform, lalu `./example-app migrate --force`, `./example-app tenants:provision`, `./example-app tenants:migrate`, dan `./example-app tenants:migration-status`.
5. Ganti binary dan `public/` HRMS, `./hrms migrate --force`, jalankan lagi.
6. Restart worker dan scheduler kedua aplikasi: mereka menjalankan kode saat dibangun.
7. Periksa `/up`, masuk sebagai satu pengguna, buka Absensi.

### Urutan rilis

Platform **tidak membaca migrasi HRMS dari server**. Ia mengompilasi berkas di `HRMS/database/tenant/` ke dalam binary-nya saat dibangun (`db::migrations!("../HRMS/database/tenant")` di `SSO-AUTH/src/tenancy/migrator.rs`, dan `build.rs` menandai folder itu agar platform dibangun ulang bila isinya berubah). Akibatnya `tenants:migrate` hanya menerapkan berkas yang **sudah ada di disk saat binary platform dibangun**. Binary platform yang lebih tua tidak mengenal migrasi baru, dan `tenants:migrate` darinya melaporkan "terbaru" padahal HRMS yang baru menolaknya.

HRMS menolak tenant yang belum sampai migrasi terbaru: semua rute HRMS yang membuka database tenant menjawab 503, yaitu `tenant_not_ready` di API dan "Organisasi sedang disiapkan" di web. Yang diperiksa adalah baris di `hrms.migrations` bernama `NEWEST_MIGRATION` (`src/shared/tenancy/runtime.rs`), yang harus sama dengan berkas terbaru di `database/tenant/` (dijaga tes `readiness_asks_for_the_newest_migration`). Saat dokumen ini ditulis nilainya `2027_01_02_100000_add_approval_to_support_calls`. Siapa pun yang menambah migrasi tenant wajib menaikkan nilai itu dalam komit yang sama.

Urutan yang benar untuk rilis yang membawa migrasi tenant baru:

1. Putuskan komit HRMS yang dirilis, **termasuk semua berkas migrasi barunya**. Jangan menambah berkas migrasi sesudah platform dibangun; bila terjadi, bangun ulang platform dan ulangi dari langkah 2.
2. Bangun platform dari checkout yang berdampingan dengan komit HRMS itu (`cargo build --release` di `SSO-AUTH`), lalu bangun HRMS dari komit yang sama.
3. Hentikan HRMS, lalu pasang binary platform baru dan restart platform. Bila rilis platform membawa migrasi pusat baru, jalankan `./example-app migrate --force` lebih dulu.
4. `./example-app tenants:migrate` (semua tenant, atau satu slug), lalu `./example-app tenants:migration-status`: **tidak boleh ada yang tertunda dan tidak boleh ada yang gagal**. Perintah keluar dengan kode 1 bila ada tenant yang gagal.
5. Pasang binary HRMS baru, `./hrms migrate --force` untuk database pusat HRMS, lalu jalankan web, worker, dan scheduler.
6. Periksa satu tenant: masuk dan buka satu halaman, atau panggil `GET /api/v1/hrms/context`. Jawaban 503 `tenant_not_ready` berarti tenant itu belum dimigrasi (ulangi langkah 4 untuk slug-nya).

Untuk mundur, pulihkan cadangan ke database baru dengan `tenants:restore`. Migrasi tidak bisa dibatalkan.

## 6. Cadangan dan pemantauan

| Yang dicadangkan | Cara | Simpanan |
|---|---|---|
| Database tenant dan pusat platform | `tenants:backup`, otomatis tiap hari oleh scheduler platform | 7 berkas terakhir di `TENANCY_BACKUP_PATH` |
| Database pusat HRMS | **Belum otomatis.** Jadwalkan `pg_dump` sendiri. | Ditentukan operator |
| Berkas unggahan HRMS | `files:backup`, otomatis 18:30 UTC | Cermin di `HRMS_FILES_BACKUP_PATH`; yang dihapus disimpan 30 hari |

- Cadangan harian berarti bisa kehilangan data sampai sehari. Target lebih ketat perlu pengarsipan WAL.
- Uji pemulihan di staging sebelum go-live, lalu berkala.
- Bila `files:backup` melaporkan banyak berkas hilang, periksa disk lebih dulu (`files:restore` mengembalikan yang hilang). Bila berkasnya memang dihapus, misalnya retensi baru dinyalakan, jalankan `files:backup --accept-missing`.
- Berkas yang dihapus retensi masih ada di cadangan sampai 30 hari, dan data yang dihapus masih ada di cadangan database sampai tergantikan.
- Pantau `/up` di kedua aplikasi, peringatan "scheduler tidak berjalan" di panel superadmin, dan `outbox:status` di HRMS.

## Mesin absensi

### Migrasi

Sekali saat naik versi, sebelum aplikasi melayani:

```sh
# di HRMS: tabel pusat attendance_devices
cargo run -- migrate
# di SSO-AUTH: kolom push di database tiap tenant (HRMS menjawab 503 untuk tenant yang belum)
cargo run -- tenants:migrate
```

### Mesin yang mengirim sendiri (ADMS)

1. Di HRMS, Pengaturan absensi → Mesin: tambah mesin dengan nomor serinya, dan isi IP publik kantor di "Jaringan yang diizinkan".
2. Di menu jaringan mesin (Comm / ADMS / Cloud Server), isi alamat dan port HRMS.
3. Di produksi alamat itu harus host `APP_URL` (host lain ditolak `400`).
4. Banyak mesin hanya bisa HTTP. Proksi di depan HRMS harus meneruskan `/iclock/*` tanpa mengalihkan ke HTTPS, dan hanya `/iclock/*`.
5. Di belakang proksi, isi `TRUSTED_PROXIES`; tanpa itu pembatasan jaringan melihat alamat proksi dan batas per IP dipakai bersama semua mesin.

### Absen dari jaringan kantor

1. Naik versi: jalankan `tenants:migrate` untuk `2026_12_15_970000` (kolom jaringan di lokasi dan absen, tabel daftar perusahaan).
2. Di belakang proksi, `TRUSTED_PROXIES` wajib benar. Salah isi berarti semua orang tampak datang dari satu alamat, dan daftar IP kantor meloloskan semua orang atau tidak seorang pun. Di Pengaturan absensi → Jaringan, "Alamat Anda sekarang" menunjukkan apa yang dilihat server; periksa dari jaringan kantor sebelum menyalakan aturan.
3. Di belakang Cloudflare atau CDN sejenis, isi `CLIENT_IP_HEADER=CF-Connecting-IP` dan masukkan alamat CDN itu ke `TRUSTED_PROXIES`. Tanpa itu, `X-Forwarded-For` dipakai.
4. Mulai dengan aturan "minta alasan dan tinjau dulu". Absen di luar jaringan tidak ditolak, hanya ditinjau, jadi daftar yang keliru tidak mengunci satu kantor. Pindah ke "tolak" setelah beberapa hari tanpa tinjauan palsu.
5. Alamat IP dilihat server dan sulit dipalsukan. Nama dan BSSID Wi-Fi dilaporkan ponsel dan bisa dipalsukan di perangkat yang dimodifikasi; pakai keduanya, atau IP saja, untuk penegakan yang kuat.
6. iOS hanya memberi nama dan BSSID Wi-Fi bila aplikasi punya hak "Access WiFi Information" (akun Apple Developer berbayar) dan izin lokasi. Tanpanya aplikasi iOS tidak mengirim Wi-Fi, dan lokasi yang mendaftar Wi-Fi menganggap absennya di luar jaringan.
7. IP, nama dan BSSID Wi-Fi disimpan pada tiap absen dan dihapus bersama absen itu menurut retensi.

### Kiosk absensi dan pengenalan wajah

Rancangan: [kiosk dan verifikasi wajah](../superpowers/specs/2026-12-15-kiosk-dan-verifikasi-wajah-design.md).

1. Naik versi, dua migrasi: dari HRMS `cargo run -- migrate` untuk `2026_12_15_020000` (tabel pusat `kiosk_tokens`), dan dari SSO-AUTH `cargo run -- tenants:migrate` untuk `2026_12_15_980000` (`kiosk_devices`, `face_references`, kolom kiosk dan wajah di `punches`). Sebelum itu tenant menjawab `503`.
2. Daftarkan kiosk di Pengaturan absensi → Kiosk: pilih lokasi dan apakah wajah dicocokkan. **Token `hkd_...` hanya tampil sekali**; yang disimpan hanya hash-nya. Hilang atau bocor: tekan ikon kunci untuk token baru, yang lama langsung mati. Mengarsipkan kiosk mematikan tokennya.
3. Program kiosk (layar di tablet) memanggil `GET /api/v1/hrms/kiosk` dan `POST /api/v1/hrms/kiosk/punches` dengan `Authorization: Bearer hkd_...`. Program itu belum disediakan; kontraknya ada di `openapi_hrms_core.yaml`. Satu ketukan = `pin` atau `code` (isi QR dari aplikasi ESS), `photo`, `Idempotency-Key`, dan `direction` bila kiosk memang punya tombol masuk/pulang.
4. PIN yang dipakai kiosk adalah PIN mesin absensi (Pengaturan absensi → Mesin). Karyawan harus ditugaskan ke lokasi kiosk. Aturan jaringan lokasi berlaku untuk alamat IP kiosk; di belakang proksi, `TRUSTED_PROXIES` wajib benar.
5. Batas laju: 120 panggilan per menit per kiosk, dan 10 percobaan per menit untuk tiap PIN atau kode yang disebut, supaya PIN tidak bisa ditebak. PIN salah dan kode salah dijawab sama.
6. Pengenalan wajah dipilih dengan `BIOMETRIC_PROVIDER`:
   - `none` (bawaan): kiosk hanya menyimpan foto sebagai bukti; kiosk "Cocokkan wajah" dan wajah acuan ditolak.
   - `stub`: tiruan pengembangan; menolak menyala bila `APP_ENV=production`.
   - `http`: `BIOMETRIC_HTTP_URL` (https di produksi) dan `BIOMETRIC_HTTP_KEY`. Dua panggilan, batas 8 detik, `Authorization: Bearer`:
     - `POST {url}/enroll` `{"image": "<base64>"}` dijawab `{"handle": "..."}` atau `{"embedding": [..]}`.
     - `POST {url}/verify` `{"image": "<base64>", "handle": "..."}` atau `{"image": "...", "embedding": [..]}` dijawab `{"similarity": 0..1, "live": true|false|null}`.
     - Foto tanpa wajah dijawab `422` `{"error": "no_face"}`. Jawaban lain yang bukan 2xx dianggap penyedia tidak tersedia: absen tetap tercatat dan menunggu tinjauan.
   - Ambang cocok 0,80. Wajah tidak cocok, foto layar (spoof), karyawan tanpa wajah acuan, dan penyedia tidak tersedia semua tercatat dan **menunggu tinjauan** di Persetujuan absensi; hanya foto tanpa wajah yang ditolak.
7. Mengganti penyedia membuat semua wajah acuan lama tidak terpakai (acuan hanya dibandingkan oleh penyedia yang membuatnya): daftarkan ulang, sampai itu absennya menunggu tinjauan.
8. Wajah acuan adalah data biometrik, data pribadi sensitif menurut UU PDP. Daftarkan hanya dengan persetujuan karyawan (kotak centang wajib; pelakunya masuk jejak audit). Yang disimpan hanya acuan terenkripsi, bukan foto pendaftaran; foto absen di kiosk disimpan seperti selfie dan dihapus setelah 90 hari. Wajah acuan **tidak terhapus otomatis** saat karyawan berhenti: hapus dari Pengaturan absensi → Kiosk.
9. Bukan bagian dari ini: layar kiosk, pencarian wajah 1:N tanpa PIN, model ONNX atau pgvector sendiri, dan liveness selain yang dilaporkan penyedia.

### Connector di komputer kantor

```sh
cargo build --release -p attendance-connector
attendance-connector --config connector.toml once    # uji sekali
attendance-connector --config connector.toml run     # jalankan sebagai layanan (systemd / Task Scheduler)
```

```toml
server = "https://hrms.contoh.co.id"
tenant = "ID perusahaan yang ditampilkan bersama kunci"
machine_id = 3
secret = "kunci mesin"          # atau variabel HRMS_MACHINE_SECRET
utc_offset = "+07:00"           # zona jam mesin
buffer = "connector.db"

[source]
type = "folder"                 # CSV/TXT/DAT: PIN, waktu; kolom lain lewat pin_column, time_column, direction_column
path = "C:/absensi/ekspor"

# atau baca basis data aplikasi mesin; ? diisi waktu mulai (PostgreSQL: $1::timestamp)
# [source]
# type = "database"
# url = "mysql://pembaca:sandi@localhost/absensi"
# query = "SELECT CAST(userid AS CHAR) AS pin, CAST(checktime AS CHAR) AS at FROM checkinout WHERE checktime > ? ORDER BY checktime"
```

Jam komputer harus tersinkron (selisih di atas 5 menit ditolak). Berkas konfigurasi memuat kunci: batasi siapa yang bisa membacanya, dan pakai akun basis data yang hanya bisa membaca.

## 7. Sebelum go-live

- [ ] Staging memakai `TENANCY_PREFIX`, `APP_KEY`, database, client SSO, dan pengirim email sendiri. Jangan menyalin data karyawan asli tanpa dasar yang sah.
- [ ] `APP_DEBUG=false`, HTTPS aktif, `APP_KEY` tersimpan terpisah.
- [ ] Scheduler dan worker jalan di kedua aplikasi.
- [ ] Pemulihan cadangan sudah dicoba.
- [ ] **Tanda tangan elektronik masih penyedia simulasi.** Jangan dipakai untuk kontrak sungguhan sebelum diganti penyedia tersertifikasi.
- [ ] **Mesin absensi** sudah diuji dengan perangkat asli, baik yang mengirim sendiri (`/iclock`) maupun lewat connector.
- [ ] **Liveness selfie belum ada.** Selfie hanya bukti foto, bukan pemeriksaan wajah.
- [ ] Keputusan retensi data diambil HR. Bawaannya mati: data tidak dihapus sampai dinyalakan (foto absen dan bukti koreksi tetap dihapus setelah 90 hari).
- [ ] Payroll dijalankan paralel dengan cara lama sebelum dipakai membayar.
- [ ] Atur di HRMS tiap tenant: lokasi, shift, hari libur, jenis cuti, rute persetujuan, dan izin tiap orang. Orang yang dibatasi per cabang tidak menerima pemberitahuan tingkat perusahaan.
