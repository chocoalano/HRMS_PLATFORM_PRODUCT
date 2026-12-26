# Task 010 — Analytics, Audit, Compliance, dan Integrasi

**Status:** `PARTIAL_RUNTIME` (Fase K1–K20 dibangun di server, API bearer, dan halaman; K21 menutup dokumen. **Tidak teruji di peramban.** Gerbang penuh hijau pada run terakhir: `cargo test` penuh 2.150 lulus dan 0 gagal (run kelima, terakhir), `npm test` penuh 1.039 lulus; dua run sebelumnya gagal acak karena timeout koneksi tenant yang kini diperbaiki. Lihat "Tidak teruji" di bawah. Status ini tidak berarti "selesai".)  
**Fase:** P0–P4 lintas modul  
**Owner:** Data/Compliance/Integration  
**Dependensi:** seluruh domain yang dilaporkan

Rancangan, keputusan D1–D21, dan bagian "Fase K1" sampai "Fase K21: yang dibangun" (penyimpangan, batasan, dan yang tidak teruji tiap fase) ada di [rancangan Task 010](../../superpowers/specs/2026-12-18-task-010-analytics-audit-integrasi-design.md); rencana kerjanya di [rencana Task 010](../../superpowers/plans/2026-12-18-task-010-analytics-audit-integrasi.md). Keputusan tiap mutation ada di [arsitektur §10](../../04_Architecture/Domain_Modular_Architecture.md). Prosedur operasi (pelepasan baris audit oleh DBA, antrean gagal, rekonsiliasi, rotasi rahasia, insiden) ada di [runbook analytics, audit, dan integrasi](../../05_Operations/Runbook_Analytics_Audit_Integrasi.md). Kontrak API ada di [`openapi_hrms_core.yaml`](../../03_API_Specifications/openapi_hrms_core.yaml).

## Yang sudah ada (2026-12-23)

| Fase | Isi | Dibuktikan dengan |
|---|---|---|
| K1 | Izin `analytics.*` dan `audit.*` (38 izin), katalog 22 metrik dalam kode, sertifikasi per tenant terikat versi, pemilik, pengaturan | tes terarah |
| K2–K4 | Kontrak baca `Feeds` dan `share_figures`, lingkup `Audience` turunan server, ambang privasi, mesin metrik, 14 dataset, ke-22 metrik berumus | tes terarah, uji mutasi |
| K5 | Definisi laporan khusus berversi, allowlist bidang, filter bertipe | tes terarah, uji mutasi |
| K6 | Run laporan: pratinjau sinkron, job `analytics:run-report`, keluaran CSV di vault dengan masa simpan, API `/reports/{report}/runs` | tes terarah, uji mutasi |
| K7 | Ekspor sensitif: grant sekali pakai, persetujuan orang lain, pencabutan, watermark, peringatan; API `.../exports` | tes terarah, uji mutasi |
| K8 | Taksonomi audit (352 aksi), `record_access` dan kolom `purpose`, indeks, log ekspor | tes terarah, uji mutasi |
| K9 | Pembaca jejak audit bermasker, rantai satu `correlation_id`, catatan koreksi, aturan retensi, legal hold, laporan "layak dilepas" | tes terarah, uji mutasi |
| K10 | Tujuh aturan anomali akses, temuan, bel, audit hak akses | tes terarah, uji mutasi |
| K11 | Envelope event v1, katalog 96 event, event cuti, lembur, dan koreksi absensi | tes terarah, uji mutasi |
| K12 | Langganan webhook keluar per tenant, rahasia lewat rujukan, pengiriman sendiri-sendiri | tes terarah, uji mutasi |
| K13 | Inbox dan webhook masuk async (`202`/`200`), konsumen e-sign | tes terarah, uji mutasi |
| K14 | Antrean gagal terpadu dari lima sumber, kirim ulang, buang | tes terarah, uji mutasi |
| K15 | Rekonsiliasi event (internal dan unggah daftar ID) | tes terarah, uji mutasi |
| K16 | Kesehatan integrasi, insiden dukungan, target SLA tanpa nilai bawaan, `integrations:watch-incidents` | tes terarah, uji mutasi |
| K17 | Halaman laporan khusus, run, ekspor, log ekspor | tes terarah, Vitest (SSR) |
| K18 | Halaman jejak audit, anomali, hak akses, retensi dan legal hold | tes terarah, Vitest (SSR), dua mutan |
| K19 | Halaman langganan, antrean gagal, rekonsiliasi, kesehatan, insiden | tes terarah, Vitest (SSR) |
| K20 | Dasbor eksekutif per persona, perincian metrik, katalog dan sertifikasi, grafik SVG | tes terarah, Vitest (SSR), lima mutan |
| K21 | OpenAPI, README ini, runbook, dokumen arsitektur, verifikasi akhir | lihat "Verifikasi akhir K21" |

Rute API (`src/routes/api.rs`) milik Task 010: `POST /reports/{report}/runs`, `GET /reports/{report}/runs/{run}`, `POST /reports/{report}/runs/{run}/exports`, `PUT .../exports/{export}` (`approve`, `reject`, `revoke`), `GET .../exports/{export}/file` (sekali pakai), dan `POST /integrations/webhooks/{provider}` (`202`, atau `200 duplicate`). Pencocokan semua rute API dengan OpenAPI ada di rancangan Task 010, "Fase K21".

## Tidak dibangun sekarang (rancangan §11)

| Hal | Alasan |
|---|---|
| Penghapusan fisik baris audit atas dasar retensi | Peran runtime sengaja tidak boleh menghapus; membuka jalan itu melemahkan bukti append-only. Yang dibangun: aturan, legal hold, laporan "layak dilepas", prosedur DBA tertulis (runbook) |
| Manajer rahasia luar (Vault/KMS) dan rotasi tanpa tumpang tindih penuh | Butuh infrastruktur dan kredensial; yang dibangun: `sealed` dan `env:HRMS_INTEGRATION_*`, tumpang tindih 24 jam |
| Adaptor ERP/akuntansi baru (Mekari Jurnal, SAP, Oracle, NetSuite) | Butuh kontrak dan kredensial penyedia nyata; langganan webhook memberi jalur umum |
| Penyedia tanda tangan tersertifikasi, penyedia push notifikasi, penyimpanan objek luar (S3) | Butuh kontrak penyedia; adaptor simulasi, email, dan disk terenkripsi tetap |
| Penjadwalan laporan berkala ke email eksternal | Email keluar berisi data pribadi di luar kendali ekspor; menunggu keputusan klien dan DLP. Tidak ada kolom jadwal |
| Gerbang tujuan/persetujuan pada seluruh ekspor CSV domain yang ada | Dicatat sebagai temuan "belum melalui gerbang" di log ekspor; migrasinya per domain tugas lanjutan |
| Rahasia webhook masuk per tenant dan penyedia kedua | Belum ada konsumen kedua; satu penyedia platform |
| API tarik `GET …/integrations/events?since=` untuk penerima | Ditunda; rekonsiliasi unggah ID cukup untuk kebutuhan hari ini |
| Deteksi anomali berbasis pembelajaran mesin, pemblokiran akun otomatis | Aturan tertulis dapat dijelaskan kepada auditor; blokir otomatis berisiko mengunci sistem |
| Tabel metrik terjadwal / gudang data | Pembacaan langsung dengan cache lima menit memadai |
| Nilai SLA, jam dukungan, pohon eskalasi, halaman status | Kesepakatan klien (Task 011); hanya tempat pengisian dan jam hitung |
| Laporan migrasi, adopsi, rilis, go/no-go, RPO/RTO, uji beban | Task 011 |
| Jejak audit atas event SSO yang dikelola paket (`updated`, `restored`, `access-changed`) | Data pusat dan dedup ada di paket `sso-sas`; mengubahnya menyentuh paket bersama |
| Pustaka grafik pihak ketiga | Komponen SVG sendiri dengan tabel setara |
| Tes kontrak OpenAPI penuh (kode status, skema badan, keamanan) | Router ke OpenAPI, nama parameter, dan OpenAPI ke router diperiksa otomatis; status, skema, dan keamanan tetap manual |

## Tidak teruji (jujur, gabungan K1 sampai K21)

Detail per fase ada di rancangan, di bagian "Tidak teruji" tiap fase; ringkasan:

1. **Uji peramban tidak pernah berhasil dijalankan** (K17 sampai K21): lingkungan agen tidak punya alat peramban, dan aplikasi dan SSO tidak dijalankan. Tes antarmuka hanya merender sisi server (SSR) dan menguji logika sebagai fungsi murni dan komposabel. Karena itu **tidak teruji**: klik pada dialog, sheet, tab, dan pemilih tanggal; tombol "Tampilkan sebagai tabel"; tab persona; dialog sertifikasi dan pemilik; dialog koreksi, penahanan, dan pelepasan; kirim ulang dan buang antrean gagal; unggah rekonsiliasi; unduhan lewat peramban; polling status run dengan pekerja antrean sungguhan; tampilan pada lebar 375 px; kontras warna grafik di tema gelap. Alur lengkap yang harus diuji manual oleh pemilik ada di rancangan, "Fase K21".
2. **Gerbang penuh**: `cargo test --workspace --no-fail-fast` dijalankan penuh tiga kali pada 2026-12-23 atas izin pemilik. Run 1 (`k21-fulltest.log`): 2.071 lulus dan 1 gagal. Run 2 (`k21-fulltest2.log`): 2.069 lulus dan 3 gagal. Semua kegagalan berupa HTTP 503 "Organisasi sedang disiapkan" atau `pool timed out while waiting for an open connection`, yaitu timeout ambil koneksi tenant (5 detik) saat mesin sibuk; tiap tes yang gagal lulus bila dijalankan sendirian, dan puncak koneksi PostgreSQL pada run 2 hanya 36 dari 100 (`k21-pgsample.log`), jadi `max_connections` bukan penyebabnya. Sesudah perbaikan pool tenant (spec, bagian "Perbaikan pool tenant") dan perbaikan agen, run 3 (`k21-fulltest3.log`): **2.086 lulus, 0 gagal** di crate `hrms` dan 10 lulus di `attendance-connector`, EXIT 0. `npm test` penuh: 81 berkas, 997 tes lulus (`k21-npmtest2.log`). Satu run hijau tidak membuktikan kegagalan acak itu hilang (run 1 dan 2 gagal pada tes yang berbeda); ia konsisten dengan perbaikan, tidak lebih.
3. **Uji mutasi sebagian**: ada untuk K2 sampai K16 dan K20; K18 hanya dua mutan; K17 dan K19 tidak ada; K1 tidak tercatat. Mutan yang selamat dicatat per fase (mis. K7 galat audit saat unduh; K14 pemeriksaan teks bebas yang ekuivalen).
4. **Perlombaan nyata**: compare-and-set dan kunci baris diuji berurutan, tidak dengan dua koneksi yang sungguh bersamaan (K5, K6, K7, K10, K13 sampai K16).
5. **Pihak luar sungguhan**: penerima webhook, penyedia tanda tangan, penyedia email/SMTP, sistem akuntansi, mesin absensi, dan DNS publik terkunci tidak dicoba (hanya HTTP tiruan dan localhost); variabel lingkungan `HRMS_INTEGRATION_*` yang sungguh ada hanya lewat sumber tiruan; pekerja antrean `database` sungguhan dan toko cache `database` tidak dipakai (tes memakai `sync`/memori).
6. **Beban dan performa**: tidak ada uji beban atas indeks audit, pemindaian anomali, "layak dilepas", feed dataset (dibaca penuh ke memori sebelum diperiksa; hasil run dan ekspor dibatasi 100.000 baris), pembuangan retensi pertama pada tenant besar, dan run mendekati batas.
7. **Kontrak API**: tes `api_contract_tests` memeriksa rute ke OpenAPI, nama parameter jalur, dan OpenAPI ke rute (kecuali `x-routed: false`). Kode status dan skema badan dicocokkan manual (hasil di rancangan, "Fase K21"); yang bukan Task 010 tidak diperiksa ulang.
8. Lainnya per fase: hari libur dan cuti pada `scheduled_days` hanya lewat fungsi laporan bersama (K3); pembanding kehadiran bulan lalu penuh dan angka bulan berjalan sampai kemarin (lihat spec "Pembanding kehadiran: bulan berjalan sampai kemarin"); cabang bel `stuck` tanpa pemegang `audit.view` (K10); titik terbit event di domain lain tidak dijalankan ulang (K11); `show` antrean gagal kini punya layar (keputusan kelompok 2), belum teruji di peramban.

## Perbaikan sesudah K21 (2026-12-23)

Triase lengkap (8 butir A diperbaiki, 14 butir B menunggu pemilik, 10 butir C tak dapat diperbaiki di sini) dan buktinya ada di rancangan, bagian "Perbaikan sesudah K21". Ringkas: kiriman akuntansi yang dibuang berlabel "Dibuang"; halaman **Persetujuan ekspor** (`/analytics/approvals`) memberi tempat bagi penyetuju tanpa `analytics.view` untuk menyetujui, menolak, dan mencabut (pencabut sah: penyetuju yang bersangkutan atau pemegang `audit.manage`); penyapu `analytics:sweep-runs` menghentikan run `queued`/`running` yang tak bergerak 20 menit; OpenAPI memakai nama parameter router dan tes kontrak dua arah; kegagalan baca vault tidak lagi disebut "berkas dibersihkan"; rentang IP khusus tambahan ditolak webhook; tombol "Ubah susunan" tak tampil bagi pemilik laporan terbagi tanpa `analytics.manage`. Gerbang terarah hijau; uji peramban dan run penuh tetap **belum**.

## Keputusan pemilik: retensi, batas baris, event v2, rahasia per tenant (2026-12-23)

Pemilik memutuskan butir 13, 14, 19, dan 20 dari triase; rancangan teknis, alasan, penyimpangan, dan bukti ada di rancangan, bagian "Keputusan pemilik: retensi, batas baris, event v2, rahasia per tenant". Ringkas: `integrations:purge-old` membuang bertahap yang sudah selesai (90/90/90/180 hari, insiden `resolved` 2 tahun; audit tidak pernah); run dan ekspor dibatasi 100.000 baris dengan penolakan berkalimat tetap; `hrms.payroll.cutoff_reopened.v2` tanpa `reason` terbit bersama `.v1` yang usang, dan pola luas hanya menerima `.v2`; variabel rahasia `env:` wajib berawalan `HRMS_INTEGRATION_<TOKEN_TENANT>_`. Tanpa migrasi. Gerbang terarah hijau (677 tes Rust, 168 tes frontend); uji peramban, run penuh, dan beban tetap **belum**.

## Keputusan pemilik kelompok 2: versi metrik, ambang anomali, identitas, SLA, pembanding (2026-12-23)

Pemilik memutuskan butir 15 sampai 18 dan 21 sampai 26 dari triase; rancangan teknis, alasan, penyimpangan, dan bukti ada di rancangan, bagian "Keputusan pemilik kelompok 2". Ringkas:

- **Versi metrik (16).** `absence_rate`, `time_to_hire`, dan `offer_acceptance_rate` kini **versi 2**. Sertifikasi lama atas v1 tidak berlaku: di tiap tenant ketiganya tampil berlabel "Belum tersertifikasi" (operasional, jadi tetap tampil) sampai pemegang `analytics.manage` mensertifikasi ulang; prosedurnya di runbook, bagian 9. Tes penjaga mengunci sidik jari tiap `(metrik, versi)`: rumus berubah tanpa versi naik membuat tes gagal.
- **Ambang anomali dan jam kerja ekspor per tenant (18).** Halaman **Pemantauan akses** (`/analytics/settings`, `analytics.manage`): lonjakan (baris dan menit), cakupan, penolakan, jam mulai dan selesai ekspor, dan akhir pekan. Nilai yang belum diset adalah bawaan lama (30 baris dalam 10 menit, 50 karyawan, 3 penolakan, 07:00 sampai 19:00 dengan akhir pekan di luar jam kerja). Satu migrasi tenant (`2026_12_23_100000_add_access_watch_hours`, empat kolom nullable); `NEWEST_MIGRATION` naik, jadi **jalankan `tenants:migrate` sebelum aplikasi baru melayani**.
- **Identitas (21).** Halaman insiden menampilkan nama pembuka, yang mengakui, dan penyelesai (akun terhapus: "Akun sudah dihapus"); halaman antrean gagal punya tampilan isi bermasker menurut katalog (kunci di luar katalog tidak tampil sama sekali, termasuk kuncinya). Id akun platform tetap hanya bagi penyaring `audit.view`.
- **SLA (23).** Target tetap kosong. Arti tingkat S1 layanan mati total, S2 fungsi utama terganggu, S3 sebagian fungsi terganggu, S4 gangguan kecil, tertulis di panduan halaman dan pilihan tingkat dari satu tabel; tanpa angka menit atau jam.
- **Pembanding kehadiran (26).** Kartu tingkat terlambat dan tingkat mangkir dibandingkan dengan **bulan lalu penuh** ("dibanding bulan lalu (penuh)"); jumlah mutlak dan laju per periode tetap dibandingkan dengan hari yang sama bulan lalu, agar bulan berjalan yang sebagian tidak tampak turun dari bulan penuh. Angka bulan berjalan kedua kartu itu dibaca **sampai kemarin** (hari yang sudah selesai), jadi tidak berubah menurut jam baca; pada tanggal 1 belum ada hari yang selesai, jadi kartu membaca bulan lalu penuh dan menyebut tanggalnya. Akibatnya angka kehadiran tertinggal satu hari (keputusan pemilik).
- **Dipertahankan tanpa kode (15, 17, 22, 24, 25).** Klasifikasi payroll/legal; ambang privasi; daftar kartu persona; daftar "belum melalui gerbang"; nama laporan di jejak audit, status `cancelled` run, dan penjadwalan email. **Prasyarat operasional:** definisi "bruto" payroll wajib disetujui HR dan Finance secara tertulis **sebelum** metrik payroll (`payroll_gross_total`, `payroll_variance`, `overtime_cost`) disertifikasi (runbook, bagian 9).

## Batasan dan keputusan yang menunggu pemilik

Semua keputusan produk di rancangan diambil sendiri oleh pelaksana dan **boleh dikoreksi pemilik**. Yang paling berdampak:

- ~~Kelas metrik `payroll` dan `legal`; definisi bruto~~ **Diputuskan pemilik (2026-12-23): dipertahankan.** Laporan `legal` tidak ditolak karena dataset daftar karyawan dipakai bersama (K1, K6). Definisi "bruto" wajib disetujui HR dan Finance secara tertulis sebelum metrik payroll disertifikasi (prasyarat operasional).
- ~~Teks katalog `absence_rate`, `time_to_hire`, `offer_acceptance_rate` diubah tanpa menaikkan versi~~ **Diputuskan pemilik dan diterapkan (2026-12-23)**: ketiganya versi 2, sertifikasi v1 tidak berlaku, dan tes penjaga mengunci sidik jari tiap versi. Dampak: tiap tenant harus mensertifikasi ulang ketiganya (runbook, bagian 9).
- ~~Ambang privasi bawaan 5~~ **Diputuskan pemilik (2026-12-23): dibiarkan.** Atasan dengan tim di bawah ambang tidak mendapat angka kinerja (K4); penyingkapan komplementer di luar satu metrik tidak dicegah (K2).
- Peran bawaan: tidak ada yang memegang `audit.*` dan `integrations.manage`; persona Eksekutif ditawarkan bagi lingkup perusahaan atau cabang dan tidak ada peran bawaan "eksekutif" (K1, K20).
- Retensi audit bawaan **tanpa aturan**; lantai 5 tahun (K9). ~~Ambang dan tingkat anomali bawaan (K10); jam kerja 07.00–19.00, akhir pekan di luar jam kerja (K7)~~ **Diputuskan pemilik dan diterapkan (2026-12-23)**: nilai itu kini bawaan, dan tiap tenant dapat mengubah ambang dan jam kerja lewat `/analytics/settings`; tingkat keparahan per aturan tetap di kode.
- ~~Daftar "belum melalui gerbang" di log ekspor~~ **Diputuskan pemilik (2026-12-23): dipertahankan.**
- ~~`hrms.payroll.cutoff_reopened.v1` membawa `reason` (teks bebas) dan langganan `hrms.payroll.*` atau `*` menerimanya~~ **Diputuskan pemilik dan diterapkan (2026-12-23)**: `.v2` tanpa `reason` terbit bersama `.v1` yang kini **usang**; `*` dan `hrms.payroll.*` hanya menerima `.v2`; hanya langganan yang menyebut `.v1` tersurat masih menerimanya. Syarat penghentian `.v1` (tanpa tanggal): tidak ada lagi langganan tersurat ke `.v1` dan penerima global sudah memakai `.v2`.
- ~~Ruang nama `HRMS_INTEGRATION_*` satu untuk seluruh proses~~ **Diputuskan pemilik dan diterapkan (2026-12-23)**: nama variabel wajib `HRMS_INTEGRATION_<TOKEN_TENANT>_<NAMA>` (token = id platform tenant, 32 digit heksadesimal huruf besar), diperiksa saat simpan dan saat kirim; langganan lama ditandai "Perlu diganti", gagal dengan alasan tetap, dan membunyikan satu bel. Batasan baru: awalan memisahkan nama, bukan proses (semua variabel tetap di satu lingkungan).
- ~~Tidak ada retensi untuk lima tabel integrasi~~ **Diputuskan pemilik dan diterapkan (2026-12-23)**: `integrations:purge-old` (harian) membuang hanya yang sudah selesai: pengiriman webhook, inbox, dan catatan aksi DLQ 90 hari, run rekonsiliasi 180 hari, insiden `resolved` 2 tahun; baris audit tidak pernah dibuang otomatis. Batasan baru: catatan aksi sumber `outbox` dipertahankan (penanda satu-satunya); rekonsiliasi internal menolak jendela lebih dari 89 hari ke belakang; `event_id` inbox yang dikirim ulang lebih dari 90 hari kemudian diterima sebagai baru; beban pembuangan besar belum diuji.
- ~~Batas baris run dan ekspor~~ **Diputuskan pemilik dan diterapkan (2026-12-23)**: 100.000 baris per run dan per ekspor, ditolak dengan kalimat tetap ("persempit filter atau periode"), tidak pernah dipotong. Batasan baru: pembacaan feed dari domain sumber tetap dibaca penuh ke memori sebelum diperiksa; pembacaan metrik dasbor memakai batas yang sama (naik dari 50.000).
- Webhook e-sign kini menjawab `202` sebelum diterapkan (perubahan perilaku yang disengaja, K13); baris inbox `dead` hanya bisa diputar ulang lewat antrean gagal.
- ~~Nama laporan masuk jejak audit (K5)~~ **Dipertahankan (2026-12-23).** Id akun platform tampil di baris jejak, rantai, dan temuan hanya bagi pemegang `audit.view` (K18; tidak diubah). Nama pembuka dan penangan insiden kini tampil di halaman insiden, dan isi bermasker antrean gagal punya layar sendiri.
- Target SLA kosong sampai Task 011; arti S1 sampai S4 kini tertulis.
- **Menunggu keputusan pemilik** (sisa triase sesudah K21; butir 13 sampai 26 sudah diputuskan, lihat di atas): **batas 20 menit penyapu untuk run `queued`** (satu konstanta, `STUCK_AFTER_MINUTES`); dan, sebagai batasan baru, apakah angka bulan berjalan kartu kehadiran harus berhenti pada kemarin supaya tidak bergantung jam baca.

## Architecture placement

- Backend owner: `src/domains/analytics`, `src/domains/integrations`, serta `src/shared/audit` dan `src/shared/events`.
- Frontend owner: `resources/js/domains/analytics` dan `resources/js/domains/integrations`.
- Analytics membaca certified read model/public contract; tidak query repository internal domain secara langsung.

## Fondasi

- Certified metric catalog menjadi definisi tunggal untuk headcount, turnover, attendance, overtime, leave, payroll variance, hiring, performance, dan learning.
- RBAC memakai action (`view/create/update/approve/export/manage`) dan data scope (tenant/company/branch/department/self).
- Audit append-only, data access event, export grant, retention, masking, purpose, correlation/causation ID.
- Integrasi memakai versioned event envelope, outbox/inbox, idempotency, retry, DLQ, signed webhook, reconciliation.

## Masterdata

- Metric definition, data source, freshness, formula, owner, certification state.
- Report definition, allowlisted fields, filter/scope, schedule, output retention.
- Role/permission/scope, export grant, sensitive field classification, purpose.
- Integration connection, provider secret reference, webhook subscription, delivery status, event schema.
- Audit action/object taxonomy, retention/legal hold, incident/support record.

## Logika bisnis

1. Query/report selalu memakai server-derived tenant and scope; client filter tidak dapat memperluas hasil.
2. Sensitive export memerlukan permission, purpose, optional approval, watermark, expiry, dan alert.
3. Audit record tidak boleh update/delete; koreksi memakai compensating event.
4. Outbox ditulis atomik dengan domain mutation; inbox deduplicates event ID per consumer.
5. Webhook diverifikasi signature/timestamp/replay, lalu diproses async.
6. Report yang mempengaruhi payroll/legal harus certified dan memiliki freshness/source lineage.

## Integrasi & pelaporan

- API: `/reports/{report_id}/runs`, `/integrations/webhooks/{provider}`, domain endpoints, SSO events.
- Events: employee, attendance, timeoff, payroll, SSO account updated/suspended/restored/deleted/access changed.
- Integrasi target: accounting/ERP, attendance device, e-sign, notification provider, object storage, SSO-AUTH.
- Reports: executive dashboard, custom report, audit trail, export log, access anomaly, data reconciliation, integration health, DLQ.
- Observability: correlation ID, latency/error, queue age, webhook delivery, freshness, support incident SLA.

## Goals penerapan

- CEO/HR memperoleh laporan certified tanpa menggabungkan 4–5 Excel.
- Semua perubahan dan akses sensitif dapat ditelusuri actor/time/scope/purpose.
- Tenant/branch isolation terbukti pada read, write, export, report, background job, dan error path.
- Integrasi gagal dapat di-retry/reconcile tanpa duplicate business effect.

## Dokumentasi penggunaan

### HR/Executive

1. Pilih dashboard/report certified.
2. Isi filter dalam scope yang tersedia.
3. Periksa freshness, source lineage, dan purpose sebelum export.
4. Simpan report run ID untuk audit.

### Compliance/Security

- Review audit/event/export log, sensitive access, privilege audit, retention, incident, dan DLQ.
- Pelepasan baris audit adalah prosedur DBA di luar aplikasi: [runbook, bagian 1](../../05_Operations/Runbook_Analytics_Audit_Integrasi.md). Aplikasi hanya menghitung yang "layak dilepas".

### Integration operator

- Kelola provider reference/secret, webhook subscription, retry failed delivery, dan reconciliation berdasarkan event ID.
- Langkah demi langkah antrean gagal, rekonsiliasi, rotasi rahasia, dan insiden dukungan: [runbook](../../05_Operations/Runbook_Analytics_Audit_Integrasi.md), bagian 2 sampai 5.

### Troubleshooting

- Angka berbeda: cek metric version, freshness, cutoff snapshot, source lineage.
- Webhook gagal: cek signature, event ID, retry/DLQ, provider status.
- Export ditolak: cek role/scope/purpose/approval/field classification.


## Verifikasi akhir K21 (2026-12-23)

Hanya tes terarah, satu proses berat sekali jalan; log di folder kerja `k21-*.log`.

| Perintah | Hasil |
|---|---|
| `cargo fmt --check`, `cargo clippy --all-targets` | bersih, 0 peringatan |
| `cargo test --lib -- architecture routes_tests api_contract analytics:: integrations::tests` | 548 lulus, 0 gagal (1.524 tes di luar filter tidak dijalankan) |
| `npm run types:check`, `npm run check`, `npm run build` | lulus semua |
| vitest `domains/analytics`, `domains/integrations`, `architecture.test.ts` | 39 berkas, 388 tes lulus |
| Uji peramban alur lengkap | **tidak teruji** (tak ada alat peramban); langkah uji manual untuk pemilik ada di rancangan, "Fase K21" |
| Migrasi K1–K16 di tenant dev | terpasang: 114 migrasi di tabel = 114 berkas; yang terbaru `2026_12_18_250000_create_support_incidents` |
| Bersih-bersih | sama dengan baseline kecuali yang diizinkan (proyek lain) |

## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9). Hanya butir yang terbukti dicentang:

- [x] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya. Dijaga `architecture_tests` (tata letak, hanya lewat akar, tanpa lingkaran antardomain) dan `resources/js/architecture.test.ts`; keduanya lulus pada K21. Satu-satunya impor langsung adalah `src/routes/*.rs` ke handler, seperti domain lain.
- [x] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`. Dijaga `handlers_neither_query_nor_run_transactions`, `use_cases_are_handed_their_ports`, `repository_ports_take_a_tenant_scope`; lulus pada K21.
- [x] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10. Keputusannya tertulis di tabel itu; beberapa mutation sengaja tanpa event atau tanpa audit dan alasannya ditulis di barisnya (mis. pemindaian anomali, pensiun metrik, pembacaan jejak).
- [x] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key. `RunReportJob` (pemohon dan `run:<id>`), `ProcessInboxJob`, dan `ScanTenantJob` membawa `tenant_public_id`, `correlation_id`, dan kunci idempotensi; yang dijalankan sistem (inbox, pemindaian) tanpa aktor manusia dan menurunkan lingkupnya sendiri.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya. Keempat keadaan dibuat dan diuji **hanya di tingkat SSR dan komposabel** (Vitest, K17 sampai K20); **belum teruji di peramban**. Tidak dicentang sampai uji peramban dijalankan.
- [x] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan. 17 berkas `2026_12_18_130000` sampai `…250000`, tanpa kunci asing; semuanya terpasang di tenant dev (114 = 114). Tak ada berkas terapan yang diubah menurut catatan tiap fase (pelaksana tidak memakai git untuk membuktikannya).
- [x] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus. Run penuh ketiga 2026-12-23: `cargo test --workspace` 2.086 lulus dan 0 gagal (EXIT 0), `npm test` 81 berkas dan 997 tes lulus, `types:check` dan `npm run check` lulus, `build` lulus (v-kfix.status). Dua run penuh sebelumnya gagal acak (1 dan 3 tes) karena timeout ambil koneksi tenant, lihat spec "Perbaikan pool tenant".
