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
| `TENANCY_POOL_MAX`, `TENANCY_POOL_LIMIT` | Periksa anggaran koneksi dengan `tenants:connections` di platform. |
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

## 7. Sebelum go-live

- [ ] Staging memakai `TENANCY_PREFIX`, `APP_KEY`, database, client SSO, dan pengirim email sendiri. Jangan menyalin data karyawan asli tanpa dasar yang sah.
- [ ] `APP_DEBUG=false`, HTTPS aktif, `APP_KEY` tersimpan terpisah.
- [ ] Scheduler dan worker jalan di kedua aplikasi.
- [ ] Pemulihan cadangan sudah dicoba.
- [ ] **Tanda tangan elektronik masih penyedia simulasi.** Jangan dipakai untuk kontrak sungguhan sebelum diganti penyedia tersertifikasi.
- [ ] **Mesin absensi** sudah diuji dengan perangkat asli. Mesin mengirim ke `POST /api/v1/hrms/attendance/machines/{mesin}/punches` dengan tanda tangan HMAC; jamnya harus tersinkron.
- [ ] **Liveness selfie belum ada.** Selfie hanya bukti foto, bukan pemeriksaan wajah.
- [ ] Keputusan retensi data diambil HR. Bawaannya mati: data tidak dihapus sampai dinyalakan (foto absen dan bukti koreksi tetap dihapus setelah 90 hari).
- [ ] Payroll dijalankan paralel dengan cara lama sebelum dipakai membayar.
- [ ] Atur di HRMS tiap tenant: lokasi, shift, hari libur, jenis cuti, rute persetujuan, dan izin tiap orang. Orang yang dibatasi per cabang tidak menerima pemberitahuan tingkat perusahaan.
