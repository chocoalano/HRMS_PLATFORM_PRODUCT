# Desain: HRMS dengan Satu Database per Tenant

Tanggal: 10 Desember 2026 · Status: **menunggu persetujuan** · Menggantikan bagian penyimpanan data di `2026-12-09-hrms-design.md`

## 1. Tujuan

Data satu tenant tidak boleh bisa bocor ke tenant lain. Saat ini semua tenant berbagi satu database dan dipisahkan hanya oleh `tenant_id`: satu filter yang terlupa sudah cukup untuk membocorkan data. Setelah perubahan ini, data HR tiap tenant berada di database sendiri.

Syarat dari pemilik produk:

- Semua tenant memakai **konfigurasi koneksi yang sama** (server, port, user, password). Yang berbeda **hanya nama database**.

Catatan teknis: PostgreSQL tidak bisa berpindah database pada koneksi yang sudah terbuka. Karena itu aplikasi membuka satu pool kecil per database, semuanya dibuat dari konfigurasi yang sama dengan nama database yang diganti.

## 2. Yang dilindungi dan yang tidak

| Risiko | Terlindungi? | Oleh apa |
|---|---|---|
| Query lupa menyaring `tenant_id` | Ya | database hanya berisi satu tenant |
| ID milik tenant lain ditebak di URL | Ya | baris itu tidak ada di database yang aktif |
| Query tenant berjalan tanpa tenant terpilih | Ya (gagal tertutup) | database pusat tidak punya tabel tenant |
| Aplikasi salah memilih database | Ya | penanda identitas database (§5.3) dan filter `tenant_id` yang tetap dipakai |
| SQL injection atau server aplikasi diambil alih | **Tidak** | satu user database bisa membuka semua database |
| Password database bocor | **Tidak** | sama |

Dua baris terakhir adalah akibat langsung dari "koneksi yang sama". Menutupnya butuh user database berbeda per tenant, yang tidak dipilih (§4). Desain ini tidak boleh dijelaskan kepada pelanggan sebagai "database terisolasi oleh hak akses".

## 3. Bukan tujuan

- Kredensial database berbeda per tenant.
- Memindahkan data dari bentuk satu database. Asumsi: HRMS belum berisi data asli (belum pernah di-deploy).
- Menghapus database tenant, backup/restore per tenant, tenant di server database yang berbeda.
- Perubahan pada SSO-AUTH atau paket `sso-sas`.
- Provisioning anggota SSO massal (spec terpisah).

## 4. Pendekatan

| Pendekatan | Isi | Untung | Rugi |
|---|---|---|---|
| **A. Database milik HRMS** (usulan) | HRMS membuat dan memigrasi `hrms_tenant_<uuid>` sendiri | Tidak menyentuh SSO-AUTH; satu user database HRMS; bisa dirilis sendiri | Tiap tenant punya database di platform SSO dan satu lagi di HRMS |
| B. Menumpang database tenant SSO-AUTH | Tabel HRMS di skema `hrms` pada database yang dibuat platform | Satu database per tenant untuk seluruh ERP | SSO-AUTH harus memberi satu user HRMS hak di semua database tenant, padahal desainnya memakai role terpisah per tenant; perlu cara memberi tahu nama database; kedua aplikasi terikat |
| C. User database per tenant | Seperti A atau B, tetapi kredensial berbeda | PostgreSQL ikut menolak akses lintas tenant | Bertentangan dengan syarat "koneksi yang sama" |

Usulan: **A**.

## 5. Rancangan

### 5.1 Pembagian tabel

| Database pusat (`hrms`) | Database tiap tenant (`hrms_tenant_<uuid>`) |
|---|---|
| `users`, `tenants`, `tenant_users` | `employees`, `audit_events` |
| `sessions`, `cache`, `cache_locks` | `roles`, `permissions`, `model_has_roles`, `model_has_permissions`, `role_has_permissions` |
| `jobs`, `failed_jobs` | `tenant_identity`, `default_role_grants`, `migrations` |

- `tenants` mendapat kolom `database_name` (unik).
- Tabel tenant **tetap** punya `tenant_id` dan query tetap menyaringnya, sebagai kunci kedua.
- Foreign key lintas database tidak ada: `employees.user_id`, `audit_events.actor_user_id` dan `tenant_id` menjadi kolom biasa.

### 5.2 Nama database

`hrms_tenant_` + UUID tenant dari platform tanpa tanda hubung. Awalan dari konfigurasi (`TENANT_DB_PREFIX`, bawaan `hrms`). Nama hanya boleh `[a-z0-9_]`, maksimal 63 karakter, dihitung sekali saat tenant pertama muncul lalu disimpan. **Tidak pernah** dibentuk dari input request, slug, atau nama tenant.

### 5.3 Satu pintu menuju database tenant

Satu modul (`src/tenancy.rs`) menjadi satu-satunya yang boleh berpindah database:

```rust
/// Menjalankan `work` dengan database tenant ini sebagai tujuan semua query tenant.
pub async fn scoped<T>(tenant: &Tenant, work: impl AsyncFnOnce() -> laravel::Result<T>) -> laravel::Result<T>;
```

- Membuat koneksi bernama `tenant_<id>` dari konfigurasi pusat dengan nama database diganti, lalu `db::using_connection`.
- Saat koneksi pertama kali dibuat di sebuah proses, baca `tenant_identity`. Bila isinya bukan UUID tenant ini, atau tidak ada: tolak (503) dan catat di log. Tidak ada jalan cadangan ke database lain.
- Tidak ada "tenant aktif" global yang bisa diubah.
- Pool per tenant: maksimal 3 koneksi, minimum 0, ditutup setelah menganggur 60 detik.

### 5.4 Model dan penyimpanan framework

- Model pusat (`User`, `Tenant`, `TenantUser`) diberi koneksi tetap (`#[model(connection = "central")]`), sehingga tetap ke database pusat walaupun berada di dalam `scoped`.
- Model tenant (`Employee`, `AuditEvent`) dan tabel spatie mengikuti koneksi bawaan, yang di dalam `scoped` adalah database tenant.
- Sesi, cache, cache lock, dan antrean **dikunci ke pusat di dalam kode** (`app.rs`), bukan lewat env. Tanpa ini mereka ikut berpindah database, termasuk grant SSO yang disimpan di cache.
- Cache daftar permission spatie memakai kunci per tenant.

### 5.5 Alur request

`resolve_workspace` menentukan tenant seperti sekarang, memastikan databasenya siap (§5.6), lalu membungkus sisa request dengan `tenancy::scoped`.

Jebakan yang harus ditangani: prop bersama `auth.can` bersifat *lazy* dan dihitung saat halaman dirender, **di luar** bungkus tersebut. Closure itu harus memanggil `scoped` sendiri. Hal yang sama berlaku untuk apa pun yang berjalan setelah response keluar dari middleware.

### 5.6 Menyiapkan database tenant

Satu fungsi idempoten `tenancy::ensure_ready(tenant)`, dipanggil sebelum `scoped` pada request pertama sebuah proses untuk tenant itu:

1. Ambil lock cache `tenant-db:<uuid>`.
2. Bila database belum ada: `CREATE DATABASE`, lalu `REVOKE CONNECT ... FROM PUBLIC`.
3. Jalankan migrasi tenant yang belum jalan.
4. Tulis `tenant_identity` bila kosong. Bila berisi UUID lain: berhenti dengan galat.
5. Buat permission dan role bawaan.

Gagal di langkah mana pun berarti request dijawab 503 dengan pesan "Organisasi sedang disiapkan, coba lagi sebentar"; menjalankannya lagi melanjutkan dari yang kurang.

User database HRMS membutuhkan hak `CREATEDB`.

Perintah operasional: `tenants:migrate` (semua tenant, dijalankan saat deploy; satu tenant gagal tidak menghentikan yang lain, kode keluar bukan nol) dan `tenants:status`.

Migrasi dipisah: `database/migrations/central/` dan `database/migrations/tenant/`. Karena cabang belum pernah dirilis, migrasi yang ada disusun ulang, bukan ditambal.

### 5.7 Operasi yang menyentuh dua database

Tidak ada transaksi lintas database. Aturannya: tiap operasi harus aman diulang.

| Operasi | Cara |
|---|---|
| Kunjungan pertama | Di database tenant, satu transaksi: baris `default_role_grants` (unik per user) dan role `employee`. Setelah itu baris `tenant_users` di pusat. Role yang sudah dicabut admin tidak diberikan lagi |
| Masuk (sinkron akun dan tautan otomatis) | Per tenant. Satu tenant gagal dicatat di log dan tidak menggagalkan login |
| Akun dihapus di platform | Job antrean yang diulang sampai berhasil: lepas tautan dan catat audit di tiap database tenant (idempoten), terakhir anonimkan user di pusat. Karena platform tidak mengirim ulang event, penjaminan ada di HRMS |
| Menautkan akun | Akun diperiksa di pusat, ditulis di tenant. Tautan ke user yang sudah dihapus ditampilkan sebagai tidak tertaut |

Akibatnya, `queue:work` menjadi wajib di produksi.

### 5.8 Yang tidak berubah

Halaman, rute, hak akses, aturan import/export, dan tampilan.

## 6. Pengujian

- Tes memakai SQLite: satu berkas untuk pusat dan satu per tenant di direktori sementara. 224 tes yang ada disesuaikan dan tetap lulus.
- Tes isolasi: dua tenant berisi data; setiap rute baca, tulis, export, dan import hanya menyentuh database tenant aktif. Satu tes sengaja membaca `Employee` **tanpa** filter `tenant_id` dan memastikan hanya data tenant aktif yang muncul.
- Query model tenant di luar `scoped` harus gagal, bukan mengembalikan data.
- Penanda identitas yang salah menghasilkan 503 tanpa data.
- Sesi, cache, dan antrean tetap tertulis di pusat saat berada di dalam `scoped`.
- PostgreSQL sungguhan: penyiapan database, dua kunjungan pertama bersamaan, `tenants:migrate`, dan penyiapan yang dihentikan di tengah lalu dilanjutkan.

## 7. Kriteria selesai

1. Setiap tenant baru mendapat database sendiri secara otomatis, dari konfigurasi koneksi yang sama.
2. Tidak ada tabel berisi data HR di database pusat.
3. Semua tes §6 lulus, termasuk di PostgreSQL.
4. `.env.example` menjelaskan hak `CREATEDB`, `TENANT_DB_PREFIX`, `queue:work`, `tenants:migrate`, dan perlunya mem-backup **semua** database.

## 8. Hal yang diserahkan ke pembuat, dan yang belum dipastikan

- Cara memanggil migrator framework pada koneksi lain (`laravel::db` menyediakan `Migrator { connection, migrations }`) perlu dibuktikan dulu dengan percobaan kecil, sebagai tugas pertama. Begitu juga bahwa spatie dan `db::transaction` mengikuti `using_connection`.
- Batas koneksi PostgreSQL: jumlah proses × tenant aktif × 3 harus di bawah `max_connections` server. Bila terlampaui, diperlukan PgBouncer; itu di luar lingkup ini.
