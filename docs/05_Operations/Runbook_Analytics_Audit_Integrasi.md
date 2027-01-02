# Runbook analytics, audit, dan integrasi (Task 010)

Untuk operator integrasi, tim kepatuhan, dan DBA. Dasar pemasangan ada di `Runbook_Staging_Produksi.md`; di sini hanya prosedur yang lahir dari Task 010. Setiap langkah mengikuti perilaku kode yang ada (dirujuk di tiap bagian). Yang **tidak** didukung kode dinyatakan terang-terangan dan tidak diberi prosedur karangan.

Dua penanda dipakai di seluruh dokumen:

- **[DBA]** langkah yang butuh akses langsung ke database tenant. Aplikasi tidak bisa melakukannya, dan itu disengaja.
- **[PERINGATAN]** akibatnya tidak bisa dibatalkan atau melemahkan bukti.

## 0. Yang harus hidup

Pengiriman, pemrosesan inbox, pemantauan insiden, dan pemindaian anomali berjalan dari penjadwal. **`schedule:work` wajib hidup** dan, untuk pekerjaan yang diantrekan (run laporan, pemrosesan satu event inbox, pemindaian per tenant), **`queue:work`** juga. Jam penjadwal UTC.

| Perintah | Jadwal | Fungsi |
|---|---|---|
| `outbox:relay` | tiap menit | membuat pengiriman webhook per langganan dan mengirim ke `HRMS_WEBHOOK_URL` |
| `integrations:deliver-webhooks` | tiap menit | mengirim pengiriman langganan yang jatuh tempo |
| `integrations:deliver` | tiap menit | mengirim kiriman titik akuntansi yang jatuh tempo |
| `integrations:process-inbox` | tiap menit | memproses laporan masuk (e-sign) yang jatuh tempo |
| `integrations:watch-incidents` | tiap 5 menit | membuka insiden otomatis dan membunyikan bel SLA |
| `analytics:scan-access` | tiap 15 menit | pemindaian anomali akses |
| `analytics:sweep-runs` | tiap 5 menit | menghentikan run laporan yang masih antre atau berjalan tetapi tidak bergerak lebih dari 20 menit (pekerjaannya hilang): run dicatat gagal dan satu baris masuk jejak audit. Aman dijalankan berulang (`src/domains/analytics/application/jobs.rs`, `STUCK_AFTER_MINUTES`) |
| `analytics:purge-outputs` | harian 19:45 | menghapus berkas keluaran run yang kedaluwarsa menurut `output_retention_days` (lihat di bawah tabel) |
| `integrations:purge-old` | harian 20:00 (UTC) | membuang butir integrasi yang sudah selesai dan melewati retensi (bagian 7); tidak menyentuh baris audit |
| `outbox:status`, `outbox:retry` | manual | lihat dan hidupkan lagi event outbox yang disisihkan |

Dua pengaturan tenant memengaruhi pekerjaan di atas. Keduanya diatur pemegang `analytics.manage` di halaman pengaturan analitik (`/analytics/settings`); nilai yang tidak pernah disimpan memakai bawaan kode (`src/domains/analytics/domain/settings.rs`):

| Pengaturan | Bawaan | Rentang sah | Arti |
|---|---|---|---|
| `output_retention_days` | 7 hari | 1 sampai 30 | berapa lama berkas keluaran run laporan disimpan sebelum `analytics:purge-outputs` menghapusnya |
| `privacy_threshold` | 5 orang | 3 sampai 50 | sel yang berisi orang lebih sedikit dari ini disembunyikan (tampil `<N`) di tempat ia bisa menunjuk satu orang |

Di server, jalankan dari folder aplikasi: `./hrms <perintah>` (di mesin pengembangan: `laravel <perintah>` atau `cargo run -- <perintah>`). Daftar perintah yang terdaftar: `./hrms list`.

Izin yang dipakai (tidak ada yang dimiliki peran bawaan kecuali disebut):

| Izin | Untuk | Peran bawaan |
|---|---|---|
| `integrations.manage` | langganan, antrean gagal, rekonsiliasi, kesehatan, insiden, target SLA (se-perusahaan) | tidak ada: hibah eksplisit |
| `audit.view` | jejak audit, laporan "layak dilepas", anomali, log ekspor | tidak ada: hibah eksplisit |
| `audit.manage` | aturan retensi, legal hold, catatan koreksi, tangani anomali, cabut grant ekspor | tidak ada: hibah eksplisit |

Pemegang izin yang dibatasi cabang tidak terdaftar sebagai pemegang izin-izin ini. Administrator platform pun perlu hibah `integrations.manage`.

---

## 1. Pelepasan baris audit oleh DBA

**Aplikasi tidak pernah menghapus baris audit.** Trigger `audit_events_append_only` menolak `UPDATE` dan `DELETE`, dan `audit_events_no_truncate` menolak `TRUNCATE`; peran runtime (`..._hrms`) memegang hak tulis penuh tetapi tidak memiliki tabel dan tidak bisa mencabut trigger. Tak ada kode aplikasi yang menghapus baris `audit_events` (dijaga tes pemindaian `application_never_deletes_audit_rows`). Pelepasan fisik adalah keputusan organisasi dan pekerjaan DBA, di luar aplikasi.

### 1.1 Apa yang "layak dilepas"

Definisi ini sama dengan laporan di halaman **Kepatuhan > Retensi** (`/audit/retention`, `audit.view`), yang hanya menghitung dan tidak menghapus. Sebuah baris layak dilepas bila **semua** ini benar:

1. Aksinya punya kategori di taksonomi (`change`, `decision`, `access`, `export`, `security`, `integration`, `system`) dan kategori itu **punya aturan retensi** di tenant ini. Aturan diisi oleh `audit.manage` (5 sampai 50 tahun; lantai 5 tahun). **Bawaannya tanpa aturan**: kategori tanpa aturan tidak pernah dihitung dan tidak pernah layak dilepas. Aksi yang tidak ada di taksonomi tidak punya kategori, jadi tidak pernah dihitung.
2. `created_at` lebih tua dari jumlah tahun aturan itu (dihitung dari cap waktu UTC baris, bukan tanggal kerja zona tenant).
3. Tidak ada **legal hold yang masih berlaku** (`released_at IS NULL`) yang menahannya: hold objek (subjek baris sama dengan `jenis:id`), hold pelaku (`actor_sub` sama), atau hold periode (`created_at` di dalam periode, kedua ujung termasuk).

Laporan di halaman memberi hitungan per kategori dan bulan. Itu **angka acuan**; DBA harus mencocokkan hasil kueri sendiri dengannya sebelum menghapus.

### 1.2 Legal hold (di aplikasi, oleh `audit.manage`)

- Pasang di `/audit/retention` (atau lewat tombol "Tahan objek" / "Tahan pelaku" pada baris jejak): lingkup objek (`jenis:id`), pelaku (id platform akun), atau periode; alasan wajib (maks 500 karakter).
- Lepas: alasan wajib, hanya sekali. Hold yang sudah dilepas tidak bisa diubah lagi. Satu-satunya perubahan yang diterima tabelnya adalah pelepasan itu; hold tidak bisa dihapus (trigger `audit_legal_holds_*`).
- **Pasang hold sebelum prosedur DBA, bukan sesudahnya.** Hold tidak menahan baris yang sudah dilepas.

### 1.3 Prosedur [DBA]

Yang di luar kode dan karena itu **usulan**, bukan perilaku aplikasi, ditandai (usulan).

1. (usulan) Surat persetujuan tertulis dari pemilik data atau kepatuhan: kategori, rentang bulan, jumlah, dasar aturan retensi, dan pernyataan bahwa tidak ada sengketa atau pemeriksaan yang berjalan. Aplikasi tidak mencatat persetujuan ini.
2. Periksa hold: di `/audit/retention`, daftar hold yang berlaku dan yang dilepas. Pasang hold untuk semua yang tidak boleh hilang **sebelum** melanjutkan.
3. Catat angka acuan dari laporan "layak dilepas" (per kategori dan bulan) beserta tanggalnya.
4. Cadangkan. `./example-app tenants:backup <slug>` di platform (tujuh berkas terakhir disimpan di `TENANCY_BACKUP_PATH`), dan (usulan) salinan baris yang akan dilepas ke arsip luar yang diberi checksum, karena penghapusan tidak bisa dibatalkan.
5. Sambung ke database tenant, **bukan** sebagai role runtime. Nama database: `<TENANCY_PREFIX>_tenant_<uuid tenant tanpa tanda hubung>` (32 digit heksadesimal huruf kecil; lihat `SSO-AUTH/src/tenancy/mod.rs`, `new_database_name`, dan `SSO-AUTH/docs/tenancy-operations.md`). Pemilik tabel adalah peran `<TENANCY_PREFIX>_t<32 digit>_owner`, yang dibuat `NOLOGIN`: **tidak bisa dipakai untuk masuk**. Sambung sebagai pengguna `TENANCY_ADMIN_URL` platform (pengguna itu diberi peran pemilik oleh provisioner), lalu ambil peran itu di sesi: `SET ROLE "<TENANCY_PREFIX>_t<32 digit>_owner";`. Tanpa `SET ROLE`, pengguna admin yang bukan superuser tidak memiliki tabelnya dan `ALTER TABLE ... DISABLE TRIGGER` ditolak. Tabel ada di skema `hrms`. (Rujukan kode: `SSO-AUTH/src/tenancy/provisioner.rs`, `build_database`: `CREATE ROLE ... NOLOGIN`, `GRANT "<owner>" TO CURRENT_USER`; `tenancy::schema_owner` memakai `SET ROLE` yang sama.)
6. Pastikan database itu hanya berisi satu `tenant_id`: `SELECT DISTINCT tenant_id FROM hrms.audit_events;` harus satu nilai. Bila lebih dari satu, **berhenti**.
7. Daftar aksi tiap kategori tidak ada di database. Sumbernya taksonomi di kode (`src/domains/analytics/domain/taxonomy.rs`, fungsi `actions_of`; halaman Jejak audit memuat daftar yang sama untuk penyaring). Minta pengembang menyerahkan daftar aksi untuk kategori dan versi yang berjalan. Tidak ada ekspor daftar itu dari aplikasi.
8. Hitung dengan kueri yang meniru laporan; hasilnya harus sama dengan angka acuan (selisih kecil wajar bila ada baris baru yang lewat batas sejak laporan dibuat):

   ```sql
   SET search_path TO hrms;
   SELECT to_char(date_trunc('month', a.created_at), 'YYYY-MM') AS bulan, count(*)
   FROM audit_events a
   WHERE a.tenant_id = :tenant
     AND a.action = ANY (string_to_array(:aksi_kategori, ','))   -- 'aksi.satu,aksi.dua,...'
     AND a.created_at < ((now() AT TIME ZONE 'UTC') - make_interval(years => :tahun))
     AND NOT EXISTS (
         SELECT 1 FROM audit_legal_holds h
         WHERE h.tenant_id = a.tenant_id AND h.released_at IS NULL AND (
               (h.scope_kind = 'object' AND a.subject = h.object_kind || ':' || h.object_id::text)
            OR (h.scope_kind = 'actor'  AND a.actor_sub = h.actor_sub)
            OR (h.scope_kind = 'period' AND a.created_at >= h.period_from AND a.created_at <= h.period_until))
     )
   GROUP BY 1 ORDER BY 1;
   ```

9. (usulan) Putuskan nasib catatan koreksi. `audit_corrections` tidak punya kunci asing dan tidak bisa dihapus; bila baris yang dikoreksi dilepas, catatannya menunjuk id yang tidak ada lagi. Kode tidak menentukan ini. Usulan: jangan lepas baris yang punya catatan, dengan menambah `AND NOT EXISTS (SELECT 1 FROM audit_corrections c WHERE c.tenant_id = a.tenant_id AND c.audit_event_id = a.id)` pada kueri hapus.
10. **[PERINGATAN]** Lepas dalam transaksi pendek, per kelompok (misalnya satu bulan atau beberapa ribu baris sekali jalan, dengan `AND a.id IN (SELECT id ... LIMIT n)`), di luar jam kerja. `ALTER TABLE ... DISABLE TRIGGER` mengunci tulis tabel sampai `COMMIT`: selama itu setiap mutasi aplikasi yang menulis audit menunggu.

    ```sql
    BEGIN;
    SET LOCAL search_path TO hrms;
    ALTER TABLE audit_events DISABLE TRIGGER audit_events_append_only;
    DELETE FROM audit_events a
    WHERE ... ;   -- kondisi yang sama dengan kueri hitung, ditambah batas kelompok
    ALTER TABLE audit_events ENABLE TRIGGER audit_events_append_only;
    SELECT tgenabled FROM pg_trigger WHERE tgname = 'audit_events_append_only';   -- harus 'O'
    COMMIT;   -- atau ROLLBACK bila jumlah baris yang dihapus tidak sama dengan yang dihitung
    ```

    Bentuk ini diperiksa pada database pengembangan dalam transaksi yang dibatalkan (menghapus nol baris): trigger tampak `D` selama transaksi dan `O` sesudah `ENABLE`. Yang dilepas hanya trigger `audit_events_append_only` (untuk `DELETE`); **jangan** mematikan `audit_events_no_truncate` dan **jangan** `TRUNCATE`.
11. Periksa sesudahnya: `tgenabled = 'O'` untuk kedua trigger `audit_events_*`; hitung ulang kueri langkah 8 (harus nol untuk kelompok yang dilepas); buka `/audit/retention` dan `/audit/trail` dan pastikan halaman tetap terbaca.
12. (usulan) Catat pelepasan di sistem tiket: siapa, kapan, kategori, rentang, jumlah baris, kueri yang dipakai, nomor persetujuan, cadangan dan checksum arsip. Aplikasi tidak menulis jejak untuk pekerjaan DBA ini.

### 1.4 Yang tidak boleh

- Jangan `UPDATE` baris audit, `TRUNCATE`, atau memakai `session_replication_role = replica` (melumpuhkan semua trigger sekaligus).
- Jangan menghapus atau mengubah `audit_legal_holds` dan `audit_corrections`; trigger menolaknya dan prosedur ini tidak membutuhkannya.
- Jangan melepas baris yang ditahan hold, tidak punya aturan retensi, atau belum melewati masa simpan.
- Cadangan lama masih memuat baris yang sudah dilepas sampai berkasnya tergantikan (tujuh berkas terakhir). Pelepasan dari database tidak otomatis menghapusnya dari cadangan.

---

## 2. Antrean gagal (DLQ)

Halaman **Integrasi > Antrean gagal** (`/integrations/dead-letters`, `integrations.manage`) menyatukan lima sumber tanpa menyalinnya. Daftar paling banyak 200 butir, terbaru lebih dulu, tanpa halaman berikutnya. Daftar **tidak menampilkan isi badan**; yang tampil: sumber, nama event, rujukan, tujuan, jumlah percobaan, kalimat galat tetap, dan waktu. Isi bermasker satu butir ada di halaman **Lihat isi** (bagian 2.5).

| Sumber (`source`) | Dianggap gagal bila | Kirim ulang | Buang |
|---|---|---|---|
| `outbox` | `failed_at` terisi (10 percobaan terlewati) | percobaan 0, `failed_at` dikosongkan (sama dengan `outbox:retry`) | baris tidak diubah; dicatat di `dead_letter_actions` |
| `webhook` | pengiriman langganan berstatus `failed` | kirim ulang pengiriman yang sama (badan dan `event_id` sama); langganan yang nonaktif ditolak | status `discarded` |
| `accounting` | kiriman akuntansi `failed` | kirim ulang kiriman yang sama | status `discarded` |
| `inbox` | laporan masuk `dead` | `dead` menjadi `received`, diproses `integrations:process-inbox` berikutnya (paling lama kira-kira semenit; butuh `schedule:work`) | status `discarded` |
| `notification` | email notifikasi `failed` | diantrekan lagi, percobaan 0 | status `discarded` |

### 2.1 Melihat

- Halaman di atas, dengan penyaring `?source=`. Nilai `?source=` yang tidak dikenal **diabaikan** dan semua sumber ditampilkan (bukan 404). Sumber yang tidak dikenal menjawab 404 hanya pada alamat yang memuatnya di jalur: `/integrations/dead-letters/{source}/{item}` (lihat isi dan buang), `/integrations/dead-letters/{source}/{item}/resend`, dan `/integrations/dead-letters/{source}/resends`.
- `./hrms outbox:status` untuk outbox: per tenant jumlah yang menunggu dan yang disisihkan, dan event yang menahan antrean. Keluar dengan kode 1 bila ada yang disisihkan atau tenant tak terbaca (cocok untuk pemantauan). Yang sudah dibuang orang tidak dihitung.
- Insiden otomatis (bagian 5) terbuka bila butir gagal mencapai 10.

### 2.2 Mengirim ulang

1. Cari penyebabnya lebih dulu (penerima mati, rahasia salah, alamat ditolak): lihat **Kesehatan integrasi** dan kalimat galat butirnya. Mengirim ulang tanpa memperbaiki penyebab hanya mengulang kegagalan.
2. Per butir: tombol kirim ulang, konfirmasi. Kirim ulang tidak menerima dan tidak menyimpan alasan.
3. Massal: paling banyak **100** butir per panggilan dan satu sumber; tiap butir berdiri sendiri (hasil: terkirim ulang dan ditolak).
4. Kirim ulang kedua atas butir yang sama dijawab `422` ("tidak ada lagi di antrean gagal") dan **tidak** membuat pengiriman kedua. Butir milik tenant lain menjawab sama.
5. Audit: `integrations.dead_letter_resent` untuk outbox, inbox, notifikasi; webhook memakai `integrations.webhook_resent`, akuntansi `integrations.delivery_resent`.

Catatan perilaku yang berpengaruh:

- **Outbox berurutan.** Event lama yang dikirim ulang menahan event sesudahnya sampai terkirim atau disisihkan lagi.
- Membuang event outbox **tidak** membatalkan pengiriman webhook yang sudah dibuat untuk event yang sama; keduanya antrean terpisah.
- Penerima harus menyaring ganda lewat `event_id` (header `idempotency-key`): kirim ulang memakai `event_id` yang sama.

### 2.3 Membuang

1. Alasan wajib (1 sampai 500 karakter) dan konfirmasi.
2. Butir bertanda `discarded` (outbox: baris di `dead_letter_actions`, bukan perubahan baris) dan tidak hidup lagi: `outbox:retry` tidak mengembalikannya, `outbox:status` tidak menghitungnya, penjadwal webhook, akuntansi, dan inbox tidak mengambilnya.
3. Alasan disimpan di `dead_letter_actions`, **tidak** ditulis ke audit. Audit `integrations.dead_letter_discarded` memuat sumber, butir, rujukan, dan event.
4. Membuang kiriman akuntansi **tidak** menutup pengecualian payroll `delivery_failed`; Finance yang menutupnya. Kiriman akuntansi yang dibuang tampil "Dibuang" di halaman kiriman.

### 2.4 Yang tidak ada

- Isi badan **lengkap** tidak bisa dilihat dari aplikasi; hanya tampilan bermasker (bagian 2.5). Pemeriksaan isi lengkap adalah pekerjaan DBA dan perlu hati-hati: `webhook_deliveries.body` dan `inbox_events.payload` dapat memuat data pribadi dan uang.
- Butir yang sudah selesai dibuang bertahap (bagian 7). Yang `failed`, `dead`, dan belum ditangani tidak pernah dibuang otomatis; catatan aksi sumber `outbox` dipertahankan karena itulah satu-satunya penanda event yang dibuang.

### 2.5 Isi bermasker satu butir

Tombol **Lihat isi** pada tiap butir membuka `/integrations/dead-letters/{sumber}/{butir}` (`integrations.manage` se-perusahaan; butir yang tidak ada, sudah dibuang, atau milik tenant lain menjawab 404). Yang tampil hanya **kunci yang dijanjikan katalog event** dari pesan itu: event kelas operasional menampilkan nilainya; event tentang orang atau uang hanya menampilkan nomor rujukan (`id`, `*_id`, versi, periode) dan nilai lainnya tampil "Disembunyikan"; kunci yang tidak ada di katalog tidak tampil sama sekali (kuncinya pun tidak), begitu pula rahasia, tanda tangan, dan teks bebas. Event yang tidak dikenal katalog (mis. webhook masuk) menghasilkan isi kosong. Email notifikasi hanya menampilkan saluran, jenis, dan nomor notifikasi. Membuka halaman ini tidak mengubah apa pun dan tidak menulis baris audit.

---

## 3. Rekonsiliasi event

Halaman **Integrasi > Rekonsiliasi event** (`/integrations/reconciliation`, `integrations.manage`). Rekonsiliasi akuntansi payroll bukan di sini: ditautkan ke `/payroll/reconciliation`.

Yang dianggap "diterbitkan": event outbox yang sudah disebar (`fanned_out_at` terisi) dan terjadi dalam jendela menurut `occurred_at`, lalu disaring per langganan (pola cocok, dan dibuat sesudah langganan aktif). Event yang belum disebar relay tidak dihitung yatim. Jendela adalah hari perusahaan: mulai di awal hari pertama, berakhir di awal hari sesudah hari terakhir. **Jendela maksimum 50.000 event**; lebih dari itu ditolak, persempit tanggalnya.

### 3.1 Rekonsiliasi internal

- Memeriksa **semua langganan aktif**: tiap event yang terutang tetapi tidak punya baris pengiriman adalah "yatim" dan dibuat saat itu juga. Pengiriman dalam status apa pun (termasuk `failed` dan `discarded`) tidak dianggap yatim.
- Bisa diulang tanpa efek ganda (satu pengiriman per langganan dan event). Pengiriman yang dibuat dikirim oleh `integrations:deliver-webhooks` berikutnya; tidak ada pengiriman langsung.
- Hasil: jumlah terutang, yatim, dibuat. Run tercatat (jenis, jendela, operator, hitungan) dan audit `integrations.reconciliation_run` (tanpa ID event).

### 3.2 Rekonsiliasi dengan daftar ID dari penerima

1. Minta penerima daftar `event_id` yang mereka terima untuk jendela itu.
2. Siapkan berkas satu kolom: **UUID bentuk polos** (36 karakter). Format `.csv` (pemisah `,`, `;`, atau tab), `.xlsx`, atau `.xls`. **Maksimal 5 MB dan 50.000 ID.** Baris pertama dianggap judul bila isinya bukan UUID, selain itu ia ID. Spasi dan huruf besar-kecil disamakan.
3. Pilih jenis daftar, **satu langganan yang aktif** (langganan nonaktif ditolak), tanggal awal dan akhir, lalu unggah berkas.
4. Satu baris yang salah (bukan UUID, atau ada sel lain terisi) menolak **seluruh** unggahan dengan laporan per baris (100 baris pertama dan jumlah seluruhnya) dan tidak menulis run. Berkas tidak disimpan.
5. Hasil di `/integrations/reconciliation/{run}`, paling banyak 200 ID per kelompok (jumlah seluruhnya ditampilkan):
   - **cocok di kedua pihak** (beserta jumlah duplikat dalam daftar);
   - **kurang di penerima**: ada di HRMS, tak ada di daftar;
   - **tak dikenal di HRMS**: ada di daftar, tak terutang oleh langganan itu pada jendela itu. Termasuk ID tenant ini di luar jendela atau pola, dan ID tenant lain. Dilaporkan saja, tidak diubah.
6. **Kirim ulang yang kurang**: tombol hanya muncul bila run berjenis daftar, belum pernah dikirim ulang, ada yang kurang, dan langganannya masih aktif. **Sekali per run**: panggilan kedua ditolak dan tidak mengirim apa-apa. Per ID kurang: pengiriman `accepted` atau `failed` dihidupkan lagi (`attempts` 0); `pending` dibiarkan; `discarded` dilewati; yang belum punya baris dibuat dari event outbox; event yang sudah tidak terutang dilewati. Pengiriman tetap lewat `integrations:deliver-webhooks`. Bila pengiriman gagal lagi, pakai antrean gagal (bagian 2) atau jalankan run baru.

### 3.3 Batasan yang perlu diketahui

- Rekonsiliasi membuktikan apa yang HRMS serahkan dibanding daftar yang **dibawa operator**; ia tidak bisa membuktikan daftar itu benar, dan penerima tidak ditanya otomatis (API tarik belum dibangun).
- `occurred_at` diisi jam basis data; tepi jendela bergeser sebesar selisih jam aplikasi dan basis data.
- Hanya langganan webhook (`webhook_deliveries`). Penerima global (`HRMS_WEBHOOK_URL`) tidak punya tabel pengiriman dan tidak direkonsiliasi.
- `reconciliation_runs` menyimpan dua daftar ID per run dan dibuang 180 hari sesudah dibuat (bagian 7).
- Rekonsiliasi **internal** menolak jendela yang mulai lebih dari 89 hari lalu: pengiriman yang selesai dibuang sesudah 90 hari, dan tanpa batas ini ia akan membuat ulang pengiriman lama. Untuk event yang lebih tua gunakan rekonsiliasi dengan daftar ID penerima (yang membuat pengiriman baru hanya untuk event yang memang kurang di penerima).

---

## 4. Rotasi rahasia webhook

Rahasia penandatangan langganan (`/integrations/subscriptions`, `integrations.manage`) disimpan sebagai rujukan:

- **`sealed`**: dikirim sebagai teks (24 sampai 200 karakter), disimpan terenkripsi `APP_KEY`, tidak pernah ditampilkan lagi.
- **`env:HRMS_INTEGRATION_<TOKEN_TENANT>_<NAMA>`**: nama variabel lingkungan proses. `<TOKEN_TENANT>` ditentukan **server**, bukan diketik: 32 digit heksadesimal huruf besar dari id tenant di platform SSO (UUID tanpa tanda hubung; mis. `76280019-a476-4272-b57d-f50ef172f6ce` menjadi `76280019A4764272B57DF50EF172F6CE`). Awalan lengkap tampil di kolom isian halaman langganan. `<NAMA>` hanya huruf besar, angka, dan `_`; seluruh nama maksimal 100 karakter. Isi variabel minimal 24 karakter. Variabel diperiksa saat disimpan **dan** lagi saat mengirim; nama yang tidak berawalan milik tenant itu ditolak tanpa variabelnya dibaca. Halaman hanya menampilkan namanya.

Tanda tangan: `x-hrms-signature: sha256=<hex>` (HMAC-SHA256 atas `timestamp.body`). Selama **24 jam** setelah rotasi, pengiriman membawa dua tanda tangan: `x-hrms-signature` (rahasia baru) dan `x-hrms-signature-previous` (rahasia lama). Tidak ada penyimpanan rahasia di manajer rahasia luar.

### 4.1 Rahasia `sealed`

1. Buat rahasia baru (tombol di halaman membuatnya acak di peramban; atau ketik sendiri, minimal 24 karakter).
2. Beri tahu pemilik penerima. Penerima sebaiknya menerima tanda tangan **mana pun** dari dua header selama jendela 24 jam.
3. **Putar rahasia** di halaman langganan (`PUT /integrations/subscriptions/{id}/secret`). Rahasia lama menjadi "sebelumnya" selama 24 jam. Mengubah nama, alamat, atau pola langganan tidak menyentuh rahasia, dan mengubah langganan yang disertai `secret` ditolak.
4. Penerima memasang rahasia baru dalam 24 jam. Sesudahnya `x-hrms-signature-previous` tidak lagi dikirim.
5. Audit `integrations.subscription_secret_rotated` (jenis rujukan, tanpa nilai).

### 4.2 Rahasia dari variabel lingkungan

1. Pilih **nama baru** yang unik di bawah awalan tenant, misalnya `HRMS_INTEGRATION_<TOKEN_TENANT>_ERP_<TAHUN>`. Jangan memutar dengan mengganti isi variabel bernama sama: rujukan "sebelumnya" menunjuk nama yang sama, sehingga kedua header memuat tanda tangan rahasia baru dan penerima yang belum berganti langsung gagal verifikasi.
2. Pasang variabel itu di **semua proses** yang memerlukannya: web (memeriksa saat menyimpan) dan proses yang menjalankan `integrations:deliver-webhooks` (membaca saat mengirim). Mulai ulang proses itu; lingkungan dibaca dari proses yang berjalan.
3. Putar rahasia dengan isian `env:HRMS_INTEGRATION_<TOKEN_TENANT>_NAMA_BARU`. Variabel tidak ada, pendek, atau berawalan tenant lain ditolak saat menyimpan.
4. Penerima memasang rahasia baru dalam 24 jam. Setelah itu variabel lama boleh dibuang dari lingkungan.
5. Bila variabel hilang saat pengiriman (misalnya proses dimulai ulang tanpanya), pengiriman gagal pada percobaan itu dan masuk jadwal ulang 1, 5, 30, 120, 720 menit lalu `failed` (antrean gagal). Periksa **Kesehatan integrasi** sesudah rotasi.

### 4.3 Batasan keamanan yang diketahui

- **Awalan per tenant memisahkan nama, bukan proses.** Pengelola tenant A tidak dapat menyimpan atau memakai variabel berawalan token tenant B (diperiksa saat simpan dan saat kirim). Tetapi semua variabel tetap berada di satu lingkungan proses: siapa pun yang dapat membaca lingkungan server membaca semuanya. Batasi siapa yang memegang `integrations.manage` dan akses ke lingkungan server, dan penerima harus memeriksa `tenant_id` di badan, bukan hanya tanda tangan.
- **Langganan lama** yang menunjuk variabel tanpa awalan tenant (mis. `HRMS_INTEGRATION_ERP`) **tidak diubah otomatis**. Halaman langganan menandainya **Perlu diganti**, pengirimannya gagal dengan alasan tetap "Rujukan rahasia tidak sesuai awalan variabel organisasi ini" (tercatat di riwayat pengiriman, lalu masuk antrean gagal seperti kegagalan lain), dan pemegang `integrations.manage` mendapat satu bel. Penyelesaian: ganti nama variabel di lingkungan menjadi berawalan tenant, pasang di semua proses, lalu **Putar rahasia** dengan `env:` nama barunya (atau pakai rahasia terenkripsi). Bel selesai begitu rahasia diputar. Pengiriman yang gagal dapat dikirim ulang dari Antrean gagal. Rahasia "sebelumnya" (24 jam) yang berawalan lama tidak ikut menandatangani lagi.
- Daftar alamat non-publik yang ditolak belum memuat beberapa rentang khusus dan klien HTTP menghormati `HTTP(S)_PROXY`; di belakang proxy penguncian alamat DNS tidak berlaku.
- `webhook_deliveries.body` menyimpan salinan payload; yang sudah diterima atau dibuang dihapus setelah 90 hari (bagian 7), yang menunggu atau gagal tetap.

### 4.4 Rahasia lain (di luar langganan)

`HRMS_WEBHOOK_SECRET` (penerima global platform) dan `HRMS_ESIGN_WEBHOOK_SECRET` (laporan masuk penyedia tanda tangan) adalah variabel lingkungan tunggal untuk seluruh proses. Kode tidak mendukung masa tumpang tindih untuk keduanya: mengganti nilainya membuat tanda tangan lama gagal sampai pihak lawan memasang yang baru. Jadwalkan bersama pihak lawan dan mulai ulang proses.

---

## 5. Insiden dukungan

Halaman **Integrasi > Insiden dukungan** (`/integrations/incidents`, `integrations.manage`).

### 5.1 Alur

| Langkah | Syarat | Catatan |
|---|---|---|
| Buka | judul (maks 200 karakter), tingkat **S1 sampai S4**, rujukan opsional (pengiriman, event, run, langganan) | S1 layanan mati total; S2 fungsi utama terganggu; S3 sebagian fungsi terganggu; S4 gangguan kecil. Arti ini tertulis di panduan halaman dan di pilihan tingkat; tidak memuat angka waktu |
| **Akui** | status `open` | waktu respons tercatat pada yang pertama dari akui, mitigasi, selesai |
| **Mitigasi** | status `open` atau `acknowledged`; catatan wajib (maks 500) | |
| **Selesai** | belum selesai; catatan wajib (maks 500) | |

Peralihan memakai compare-and-set: bila dua orang menekan serentak, hanya satu berhasil. Audit: `integrations.incident_opened`, `_acknowledged`, `_mitigated`, `_resolved` (tingkat; judul dan catatan hanya di tabel). Halaman menampilkan **nama** pembuka, yang pertama mengakui, dan penyelesai (diambil dari akun platform; bukan nomor akun); akun yang sudah dihapus tampil "Akun sudah dihapus", dan insiden yang dibuka sistem tampil "Dibuka otomatis" tanpa pembuka. Nomor akun platform tidak pernah ada di halaman ini.

### 5.2 Insiden otomatis

`integrations:watch-incidents` (tiap 5 menit, tenant demi tenant) menghitung butir gagal dari kelima sumber antrean gagal (paling banyak 200 per sumber; yang dibuang tidak dihitung). **Pada 10 butir atau lebih** dan tanpa insiden otomatis yang belum selesai, ia membuka satu insiden **S3**, jenis `dead_letters`. Selama insiden itu belum selesai, tak ada insiden otomatis kedua. Perintah mencetak `N insiden dibuka, M target terlewati.` dan keluar dengan kode 1 bila ada tenant yang tak terbaca. Menjalankannya tangan: `./hrms integrations:watch-incidents`.

### 5.3 Target SLA

**Kosong sampai disepakati klien (Task 011).** Tak ada nilai bawaan. Diisi per tingkat di halaman insiden (`PUT /integrations/sla-targets/{severity}`): menit respons dan menit pemulihan, masing-masing 1 sampai 525.600 atau kosong. Selama kosong, jam SLA tidak digambar dan tidak ada bel pelanggaran; halaman menyebut "Target SLA belum disepakati". Bel (satu per pemegang `integrations.manage`, sekali per insiden dan jenis) hanya bila target tingkat itu terisi dan batas **sudah terlampaui**.

### 5.4 Penanganan

1. Buka **Kesehatan integrasi** (`/integrations/health`, dihitung saat dibuka): status per koneksi (sehat, menurun, gagal, belum dikonfigurasi, dikelola platform), umur antrean tertua, galat 24 jam, latensi p50 dan p95, kesegaran. Ambang di kode: umur antrean lebih dari 15 menit menurun dan lebih dari 60 gagal; laju galat lebih dari 10% menurun dan lebih dari 50% gagal; mesin absensi tak terdengar lebih dari 60 menit menurun dan lebih dari 24 jam gagal.
2. Akui insiden, lalu tangani penyebab (bagian 2 sampai 4), mitigasi dengan catatan, selesai dengan catatan.
3. Batasan: umur antrean adalah butir tertua yang belum sampai, bukan jatuh temponya; laju galat dan latensi memakai percobaan terakhir tiap pengiriman; penerima global hanya diukur dari outbox; insiden yang `resolved` dibuang 2 tahun sesudah diselesaikan (bagian 7), target SLA tidak.

---

## 6. Yang belum didukung

- Penghapusan baris audit oleh aplikasi (disengaja); laporan, hold, dan prosedur bagian 1 saja.
- API tarik event untuk penerima (`GET .../integrations/events?since=`); rekonsiliasi unggah ID saja.
- Manajer rahasia luar; rahasia webhook masuk per tenant dan penyedia kedua.
- Nilai SLA, jam dukungan, pohon eskalasi, halaman status (Task 011).
- Penghapusan otomatis baris audit (retensi bertahap hanya untuk lima tabel integrasi, bagian 7).
- Melihat isi badan **lengkap** butir antrean gagal dari layar (hanya tampilan bermasker, bagian 2.5).

---

## 7. Retensi bertahap tabel integrasi

`integrations:purge-old` (harian 20:00 UTC = 03:00 WIB, tenant demi tenant, tanpa tumpang tindih) membuang **hanya yang sudah selesai** setelah:

| Tabel | Dibuang bila | Sesudah |
|---|---|---|
| `webhook_deliveries` | `accepted` (sejak `accepted_at`) atau `discarded` (sejak ditandai) | 90 hari |
| `inbox_events` | `processed` (sejak `processed_at`) atau `discarded` (sejak ditandai) | 90 hari |
| `dead_letter_actions` | sumber selain `outbox` | 90 hari sejak dicatat |
| `reconciliation_runs` | semua | 180 hari sejak dibuat |
| `support_incidents` | `resolved` saja | 730 hari (2 tahun) sejak `resolved_at`; `support_sla_targets` tidak disentuh |

Tidak pernah dibuang otomatis: `pending`, `failed`, `received`, `processing`, `dead`, insiden yang belum selesai, catatan aksi sumber `outbox` (satu-satunya penanda event outbox yang dibuang; menghapusnya memunculkan event itu lagi di antrean gagal), dan **seluruh `audit_events`** (pelepasan tetap manual, bagian 1). Angkanya konstanta di `src/domains/integrations/domain/retention.rs`, bukan pengaturan; mengubahnya berarti mengubah kode.

- Tiap putaran yang membuang sesuatu menulis satu baris audit `integrations.retention_purged` (hitungan per tabel; tanpa isi). Putaran tanpa yang dibuang tidak menulis apa pun; menjalankan ulang aman.
- Keluaran perintah: `N pengiriman webhook, N webhook masuk, N catatan antrean gagal, N rekonsiliasi, N insiden dibuang.` Kode keluar 1 bila ada tenant yang tidak terjangkau; yang lain tetap diproses.
- Dampak yang perlu diketahui: pengirim yang mengirim ulang `event_id` yang sama lebih dari 90 hari setelah diproses diterima sebagai baru (konsumen harus idempoten sendiri); pengiriman yang dibuang tidak dapat lagi dilihat di halaman langganan.
- Pelepasan pertama pada tenant yang sudah lama berjalan dapat membuang banyak baris dalam satu transaksi. Jalankan di luar jam sibuk (jadwal bawaan sudah begitu) dan pantau `pg_stat_activity` bila tabel sangat besar; beban belum diuji.

---

## 8. Event usang: `hrms.payroll.cutoff_reopened.v1`

`hrms.payroll.cutoff_reopened.v1` membawa `reason` (teks bebas yang ditulis orang) dan **sudah usang**. Penggantinya, `hrms.payroll.cutoff_reopened.v2`, membawa `period`, `from_state`, `from_version`, `to_version` tanpa `reason`. Selama masa transisi keduanya diterbitkan dalam transaksi yang sama saat periode dibuka kembali.

- Langganan berpola luas (`*` dan `hrms.payroll.*`) **hanya menerima `.v2`**: tidak ada duplikat dan tidak ada teks bebas. Hanya langganan yang menyebut `hrms.payroll.cutoff_reopened.v1` **secara tersurat** masih menerimanya; halaman langganan menandainya usang dan memberi peringatan teks bebas.
- Penerima global platform (`HRMS_WEBHOOK_URL`) tetap menerima kedua versi selama transisi.
- **Syarat `.v1` dihentikan** (tanpa tanggal yang dikarang): tidak ada langganan yang menyebut `.v1` secara tersurat di tenant mana pun, dan penerima global sudah memakai `.v2`. Pemeriksaan: halaman langganan tiap tenant (bagian "Event yang dikirim"), dan `select id, patterns from hrms.integration_subscriptions where patterns::text like '%cutoff_reopened.v1%'` di tiap basis data tenant. Sesudah syarat terpenuhi, `.v1` dihapus dari kode dan katalog dalam perubahan terpisah.

---

## 9. Sertifikasi ulang metrik berversi baru

Sertifikasi terikat versi rumus. Rumus `absence_rate` (Tingkat mangkir), `time_to_hire` (Waktu sampai diterima), dan `offer_acceptance_rate` (Tingkat offer diterima) berubah sesudah dirilis dan kini **versi 2**. Akibatnya, di setiap tenant yang pernah mensertifikasi ketiganya pada versi 1:

- sertifikasi lama **tidak berlaku** untuk versi 2; kartu dasbor dan laporan yang memakai metrik itu tampil berlabel "Belum tersertifikasi" (ketiganya `operational`, jadi angkanya tetap tampil dan masih dapat diekspor; hanya metrik `payroll` yang tak tersertifikasi tersembunyi, dan ketiganya bukan payroll);
- halaman **Katalog metrik** menyebut "Belum tersertifikasi pada versi 2 (v1 sudah disertifikasi): ... perlu disahkan ulang";
- baris sertifikasi lama tidak dihapus dan tetap menyebut versi yang dulu disahkan.

Langkah **[pemegang `analytics.manage`]** per tenant: buka Katalog metrik, periksa rumus versi 2 (teksnya tertulis di katalog), cocokkan angkanya dengan angka yang sudah dipegang, lalu tekan **Sertifikasi** pada tiap metrik. Pemilik dan yang mensertifikasi harus orang berbeda (kecuali satu-satunya pemegang `analytics.manage`, dengan catatan). Sertifikasi ulang menulis `analytics.metric_certified` dan menerbitkan `analytics.metric_certified.v1` seperti biasa.

**Untuk pengembang:** tes `catalog_tests::a_formula_never_changes_without_its_version_rising` mengunci sidik jari tiap `(metrik, versi)`. Mengubah nama, rumus, dataset, agregat, kelas, atau kesegaran sebuah metrik tanpa menaikkan `version` di `domain/metrics.rs` dan menambah baris sidik jari di tes membuat tes gagal; tes tidak melihat sejarah berkas, jadi mengubah baris yang sudah ada tetap perlu ditolak dalam tinjauan.

**Prasyarat operasional metrik payroll (keputusan pemilik).** Kelas `payroll` dan `legal` dipertahankan (metrik payroll tak tersertifikasi tersembunyi). Definisi **"bruto"** yang dipakai `payroll_gross_total`, `payroll_variance`, dan `overtime_cost` **wajib disetujui HR dan Finance secara tertulis sebelum metrik payroll disertifikasi**; catatan validasi sertifikasi menyebut dokumen persetujuannya. Aplikasi tidak memeriksa ini; ini kewajiban prosedur.

---

## 10. Pemantauan akses per tenant

Halaman **Analitik > Pemantauan akses** (`/analytics/settings`, hanya `analytics.manage` se-perusahaan; yang lain 403) menetapkan angka milik organisasi untuk aturan anomali dan jam kerja ekspor. Angka yang tak pernah diubah adalah bawaan aplikasi, dan halaman menyebut "Memakai nilai bawaan".

| Pengaturan | Bawaan | Batas |
|---|---|---|
| Lonjakan: baris akses atau ekspor oleh satu orang | 30 | 10 sampai 200 |
| Lonjakan: dalam berapa menit | 10 | 1 sampai 60 |
| Cakupan: karyawan berbeda dibuka satu orang dalam sehari (zona tenant) | 50 | 10 sampai 500 |
| Penolakan beruntun dalam satu jam | 3 | 2 sampai 20 |
| Jam mulai dan selesai kerja ekspor (zona tenant) | 07:00 dan 19:00 | mulai 0 sampai 23, selesai 1 sampai 24, mulai harus lebih awal dari selesai |
| Sabtu dan Minggu di luar jam kerja | ya | |

- Pemindaian (`analytics:scan-access`) dan peringatan unduhan di luar jam kerja membaca pengaturan tenant aktif saat itu. **Temuan yang sudah ada tidak dihitung ulang**; yang baru dinilai dengan angka baru, jadi memperlonggar angka tidak menghapus temuan lama dan memperketat tidak membuat temuan baru dari jendela yang sudah dipindai dan dicatat.
- Aturan "ekspor pertama" tidak punya angka. Tingkat keparahan per aturan tetap di kode.
- Jejak audit mencatat `analytics.settings_saved` dengan **nama** yang berubah (`anomaly_burst_accesses`, `anomaly_burst_minutes`, `anomaly_distinct_employees`, `anomaly_refusals`, `export_hours_from`, `export_hours_until`, `export_weekend_rest`), bukan angkanya. Menyimpan angka yang sama tidak menulis apa pun.
- **Migrasi:** `2026_12_23_100000_add_access_watch_hours` menambah empat kolom nullable di `analytics_settings`. Aplikasi menolak melayani basis data tenant yang belum mencatat migrasi terbaru, jadi jalankan `tenants:migrate` (platform) untuk semua tenant **sebelum** aplikasi baru melayani.
- Angka di tabel `analytics_settings` yang diubah tangan di luar batas dijepit ke batas saat dibaca; sepasang jam yang setengah terisi atau tidak berurutan diabaikan (jam bawaan dipakai).
