# HRMS: Karyawan, Import/Export, dan Permission per Karyawan, dengan Login SSO

Tanggal: 2026-12-09 · Status: menunggu persetujuan

## 1. Tujuan dan alasan

Aplikasi HRMS baru yang memakai platform SSO, dibangun dengan Laravel for Rust. HRMS **tidak punya login sendiri**: identitas global datang dari platform SSO (`SSO-AUTH`) lewat package `sso-sas`. HRMS memegang data karyawan dan hak akses di dalam HRMS.

Versi pertama membuktikan tiga hal:

1. **Login SSO** end-to-end: masuk, sesi diverifikasi ulang, logout dan penarikan akses dari platform ikut berlaku.
2. **CRUD karyawan**, plus **import** dan **export** (XLSX dan CSV).
3. **Permission per karyawan di dalam HRMS** dengan `spatie-laravel-permission`, dibatasi per tenant. Setiap orang bisa mengakses data dirinya sendiri (self-service) sesuai permission yang ia pegang.

Dasarnya adalah PRD-05 (HRMS-01, HRMS-06, HRMS-09 sebagian), dengan satu penyimpangan yang disengaja: PRD menyebut "independent Nuxt", sedangkan `sso-sas` hanya bekerja di Laravel for Rust, jadi stack mengikuti permintaan.

## 2. Sasaran, bukan-sasaran, anti-sasaran

**Sasaran**
- Satu orang bisa punya akses ke beberapa tenant. Datanya terpisah rapat per tenant.
- Karyawan hasil import bisa ada sebelum orangnya pernah login.
- HR bisa memberi dan mencabut role atau permission tiap orang tanpa mengubah kode.

**Bukan-sasaran (versi ini)**
- Absensi, cuti, payroll, offboarding, rekrutmen, struktur organisasi (departemen dan jabatan hanya teks bebas).
- Event keluar (`hrms.employee.*.v1`), API karyawan untuk aplikasi lain, integrasi FATMS.
- SSR, notifikasi email, multi-bahasa (UI berbahasa Indonesia).

**Anti-sasaran (gagal walau teknisnya jalan)**
- HRMS punya halaman registrasi, password, atau reset password sendiri.
- Tenant diambil dari input request tanpa dicocokkan dengan akses dari platform.
- Data satu tenant terlihat di tenant lain, di daftar, detail, export, maupun laporan error import.
- Menjadikan `app_role` dari platform SSO sebagai pengganti permission operasional HRMS.

## 3. Batasan

- Laravel for Rust 0.1.x (beta), Rust 1.99+, `laravel-rust` 0.1.6, `spatie-laravel-permission` 0.1.4.
- `sso-sas` dipakai sebagai path dependency: `../SSO-AUTH/packages/sso-sas`.
- `sso-sas` menyimpan grant di **cache**, jadi cache harus dipakai bersama semua proses (cache database atau Redis, bukan memori).
- `sso-sas` tidak mengenal "tenant aktif": HRMS yang memilih dan memeriksanya.
- ID team di spatie bertipe `i64`, sedangkan ID tenant platform berupa UUID: perlu tabel pemetaan.
- Callback OIDC dari package adalah `/auth/sso-sas/callback`, bukan `/callback` seperti contoh di dokumen integrasi.
- Library import/export (`calamine`, `rust_xlsxwriter`, `csv`) belum ada di cache Cargo lokal: ketersediaan di registry dicek di awal rencana.

## 4. Pendekatan yang dipertimbangkan

| | Isi | Hasil |
|---|---|---|
| **A. Karyawan dan akun dipisah** | `employees` (data kepegawaian) dan `users` (akun SSO, kunci `sub`), ditautkan lewat `employees.user_id` yang boleh kosong | **Dipilih** |
| B. Satu tabel | Karyawan sama dengan user | Ditolak: `Account::sync` mencari akun lewat `sub`, jadi karyawan hasil import tanpa login butuh `sub` palsu. Bertentangan dengan PRD ("HRMS bukan penyimpan identitas global"). |

Alasan A: sesuai PRD, import tidak bergantung pada login, dan putusnya akses SSO tidak menghapus data kepegawaian.

## 5. Desain

### 5.1 Stack
Laravel for Rust, Inertia + **Vue 3 + TypeScript + Tailwind 4 + shadcn-vue**, Vite Plus (seperti kerangka bawaan, dengan plugin React diganti plugin Vue). Database Postgres (`DATABASE_URL`); tes memakai SQLite in-memory bila migrasi cocok. Sesi dan cache disimpan di database.

Kerangka bawaan memakai React: root template (`resources/views/app.html`) memakai `vite_react_refresh()` dan entry `.tsx`. Keduanya diganti ke entry `app.ts` dan halaman `.vue`.

### 5.2 Data (semua tabel domain punya `tenant_id`)

- `tenants`: `id` (i64), `sso_tenant_id` (UUID, unik), `slug`, `name`. Dibuat otomatis saat sebuah tenant pertama kali muncul di akses seseorang.
- `users`: `id`, `sub` (unik), `name`, `email`, `suspended`, `deleted_at`. Model `User` mengimplementasi `Account`.
- `tenant_users`: `tenant_id`, `user_id`, `last_seen_at`. Daftar orang yang pernah masuk ke tenant itu. Dipakai layar permission, bukan untuk otorisasi.
- `employees`: `tenant_id`, `employee_number` (unik per tenant), `full_name`, `email`, `phone`, `birth_date`, `gender`, `department`, `position`, `hire_date`, `status` (`active`, `inactive`, `terminated`), `address`, `user_id` (boleh kosong), `deleted_at`. Tanpa data gaji.
- Tabel spatie dengan **teams aktif**: `team_id` = `tenants.id`.
- `audit_events`: `tenant_id`, `actor_user_id`, `action`, `subject`, `meta` (JSON), `created_at`. Dicatat untuk import, export, perubahan permission, dan penautan akun.

### 5.3 Login dan sesi
- `/login` mengarahkan ke `/auth/sso-sas/redirect`. Rute yang butuh login diberi `(Authenticate, Verify::<User>::new())`. Logout lewat `POST /auth/sso-sas/logout`.
- `.env`: `SSO_SAS_URL`, `SSO_SAS_CLIENT_ID`, `SSO_SAS_CLIENT_SECRET`, `SSO_SAS_HOME`, `SSO_SAS_LOGOUT_REDIRECT`.
- Pendaftaran di platform SSO: `sso:client "HRMS" --app hrms --redirect <host>/auth/sso-sas/callback --logout-redirect <host>/ --launch-url <host>/`, plus alamat backchannel-logout dan events dari package.
- `Account::sync` membuat atau memperbarui `users` berdasarkan `sub`. `suspended` menandai akun. `deleted` menganonimkan baris `users` dan memutus `employees.user_id`, sedangkan data karyawannya tetap ada karena milik HR.

### 5.4 Tenant aktif
Extractor `Workspace` dipakai di setiap handler berdata:
1. Ambil `Sso` dan tenant aktif dari sesi (kunci milik HRMS).
2. Cocokkan dengan `Sso::tenants()`. Tidak cocok berarti 403.
3. Satu tenant dipakai otomatis, banyak tenant dipilih lewat halaman pemilih. Mengganti tenant lewat POST yang divalidasi.
4. Buat baris `tenants` dan `tenant_users` bila belum ada, lalu bekerja dengan `tenant_id` lokal.

Setiap query domain wajib difilter `tenant_id` dari `Workspace`, tidak pernah dari input.

### 5.5 Permission
Tiga lapis, sesuai PRD ("Owner can configure application but operational permissions require explicit grants"):

- **Platform SSO** menentukan siapa boleh membuka HRMS dan siapa admin aplikasi (`app_role = admin`).
- **Admin aplikasi** otomatis boleh `permissions.manage`. Hak operasional lain harus diberikan lewat spatie, dan pemberian itu dicatat di `audit_events`.
- **Spatie (teams)** memegang sisanya.

Permission:

| Permission | Arti |
|---|---|
| `employees.view` / `.create` / `.update` / `.delete` | CRUD data karyawan tenant |
| `employees.import` / `employees.export` | Import dan export |
| `permissions.manage` | Mengatur role dan permission orang lain |
| `self.view` / `self.update` | Melihat dan mengubah data diri sendiri (telepon, alamat) |

Role bawaan dibuat per tenant saat tenant pertama muncul: `employee` (`self.*`), `hr_officer` (`employees.view/create/update/import/export`), `hr_manager` (semua `employees.*`). Orang yang pertama kali masuk ke sebuah tenant otomatis mendapat role `employee`.

Aturan self-service: `employees.user_id == user.id`. Dengan `self.update`, hanya `phone` dan `address` yang bisa diubah sendiri. `status`, `position`, dan `department` tidak.

### 5.6 Penautan karyawan ke akun
- Otomatis: karyawan dengan `user_id` kosong ditautkan ke user yang emailnya sama (tanpa membedakan huruf besar kecil) **dan** `email_verified = true`, baik saat user masuk maupun saat karyawan dibuat atau diimpor.
- Manual: orang dengan `employees.update` bisa menautkan atau melepas akun dari daftar `tenant_users`. Setiap perubahan dicatat.

### 5.7 CRUD karyawan
Halaman: daftar (cari, filter status, filter departemen, paginasi), detail, buat, ubah. "Hapus" berarti soft delete dan nomor karyawan tetap terpakai. Validasi dilakukan di server dengan request bertipe. Handler memakai CRUD standar, sedangkan import, export, dan penautan masing-masing handler terpisah.

### 5.8 Import dan export
- **Export** (`employees.export`): XLSX atau CSV, memakai filter daftar yang sedang aktif, hanya tenant aktif.
- **Import** (`employees.import`): unduh template, unggah XLSX atau CSV (maks 5.000 baris dan 5 MB). Seluruh file divalidasi dulu. **Satu baris salah berarti tidak ada yang disimpan**, dan layar menampilkan daftar nomor baris beserta alasannya (bisa diunduh). Bila semua valid, data diterapkan dalam satu transaksi. Kunci upsert adalah `employee_number` di dalam tenant. Berjalan sinkron, tanpa antrean.
- Kolom sel yang diawali `= + - @` ditulis ke export dengan awalan pengaman agar tidak dieksekusi sebagai rumus saat dibuka di Excel.

### 5.9 Antarmuka
Bahasa Indonesia. Pemilih tenant (bila perlu), dashboard sederhana, Karyawan (daftar, detail, form, import), Izin (daftar orang di tenant, role, permission langsung), Profil Saya (self-service), halaman 403 dan 404. Navigasi hanya menampilkan menu yang boleh dipakai, tetapi **server tetap memeriksa** setiap permintaan.

### 5.10 Pengujian
Tes fitur memakai `sso_sas::testing::FakePlatform`. Setiap persyaratan punya jalur sukses dan jalur ditolak:
- login, sesi dicabut, akses tenant dicabut, `account-deleted`;
- tenant lain dan ID tenant yang dipalsukan ditolak;
- tanpa permission ditolak, dengan permission diizinkan;
- self-service: hanya data sendiri, hanya kolom yang diizinkan;
- import: sukses, satu baris salah berarti tidak ada yang tersimpan, upsert, batas ukuran; export mengikuti filter dan terisolasi per tenant.

## 6. Diserahkan ke pembangun
Struktur modul dan nama file, detail tampilan komponen shadcn-vue, aturan format kolom template import, jumlah baris per halaman, dan penamaan kunci sesi.

## 7. Keputusan yang saya ambil sendiri (belum disepakati)
1. Admin aplikasi hanya mendapat `permissions.manage` otomatis, dan tidak otomatis boleh semua hal (mengikuti PRD).
2. Import bersifat semua-atau-tidak-sama-sekali, dengan batas 5.000 baris.
3. Departemen dan jabatan berupa teks bebas.
4. Hapus karyawan berarti soft delete.
5. Penautan otomatis lewat email terverifikasi.
6. Tabel `audit_events` ringan masuk di versi ini.
7. Postgres untuk jalan, SQLite untuk tes bila memungkinkan.
8. Orang yang belum tertaut ke data karyawan melihat halaman "Profil Saya" berisi pesan bahwa akunnya belum tertaut, tanpa data apa pun.
9. Uji manual end-to-end butuh instance SSO-AUTH yang berjalan dan satu klien terdaftar. Tes otomatis tidak butuh itu karena memakai `FakePlatform`.
