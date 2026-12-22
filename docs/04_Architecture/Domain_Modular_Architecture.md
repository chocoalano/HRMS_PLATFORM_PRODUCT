# Domain-Modular Architecture

Status: **canonical target architecture**  
Tanggal: 2026-12-13  
Scope: backend Rust/Laravel for Rust dan frontend Inertia/Vue/TypeScript

Dokumen ini menetapkan arsitektur domain-first untuk menjaga scalability dan maintainability HRMS. Satu domain menjadi unit vertical slice dari route sampai database adapter dan dari frontend page sampai type/API client.

## 1. Hasil pemeriksaan struktur saat ini

### Backend saat ini

Runtime saat ini masih memakai folder horizontal:

```text
src/http/handlers/*.rs
src/actions/*.rs
src/models/*.rs
src/tenancy.rs
```

Contoh employee handler secara langsung mengimpor permission, audit, linking, workspace, model, melakukan query, transaction, mapping Inertia view, dan business decision dalam satu module. Import action juga langsung mengimpor model, transaction, linking, dan audit. Ini bekerja untuk MVP, tetapi membuat boundary domain dan application use case sulit terlihat.

Temuan penting:

- `src/http/handlers/employees.rs` langsung memakai `Employee::filtered`, `create!`, `update!`, `db::transaction`, `linking`, dan `audit`.
- `src/actions/employee_import.rs` memuat parsing, validation, deduplication, persistence, linking, transaction, dan audit dalam satu action.
- `src/models/employee.rs` menggabungkan persistence model, filter/query, form input, dan status domain.
- `src/actions/access.rs`, `src/http/workspace.rs`, dan `src/tenancy.rs` adalah cross-cutting foundation yang belum dipisahkan dari domain delivery contract.

### Frontend saat ini

Frontend sudah mengelompokkan page employee pada `pages/employees`, tetapi domain boundary belum konsisten:

```text
resources/js/components/EmployeeTable.vue
resources/js/components/EmployeeStats.vue
resources/js/pages/employees/*.vue
resources/js/types/index.ts
```

Employee-specific components masih berada di global `components`, sedangkan `Employee`, `Permission`, `Role`, dan page contracts berada di global `types/index.ts`. UI primitives memang tepat berada di shared library, tetapi feature components, composables, API client, schemas, dan types sebaiknya mengikuti domain.

## 2. Prinsip target

1. **Domain adalah unit organisasi utama.** Backend dan frontend memakai nama domain yang sama.
2. **Handler/controller tipis.** Handler hanya autentikasi, parsing DTO, memanggil service, dan memetakan response/error.
3. **Service/application use case memegang orkestrasi.** Service menjalankan policy, authorization intent, transaction boundary, event/outbox, dan koordinasi repository.
4. **Repository memegang persistence.** Query SQL/ORM, pagination, locking, eager loading, dan database-specific detail tidak bocor ke handler atau domain policy.
5. **Domain rules tidak bergantung pada HTTP, Inertia, Vue, SSO client, atau database driver.** Domain menerima value object/command dan mengembalikan domain result/error.
6. **Repository interface didefinisikan dekat application/domain.** Implementasi PostgreSQL berada di infrastructure; test memakai in-memory/fake repository bila sesuai.
7. **Cross-cutting tetap shared.** Auth, tenancy, errors, audit, events, pagination, file storage, notification, clock, and observability tidak diduplikasi dalam domain.
8. **Tidak ada generic repository besar.** Repository harus mencerminkan aggregate/use case sehingga query dapat dioptimalkan dan diuji.
9. **SSO-AUTH tetap boundary.** Identity, tenant membership, app access, provisioning, dan database lifecycle tidak dipindahkan menjadi domain HRMS lokal.
10. **Vertical slice lebih penting daripada folder kosmetik.** Perubahan satu domain idealnya dapat ditelusuri dari route → service → repository → event → frontend page/type/test.

## 3. Target backend layout

```text
src/
├── app.rs
├── main.rs
├── routes/
│   ├── mod.rs
│   ├── web.rs
│   └── api.rs                # API sistem lain, dan `devices` untuk mesin absensi (/iclock)
├── shared/
│   ├── auth/                 # SSO verification, permission context
│   ├── tenancy/              # TenantContext, scoped connection adapter
│   ├── database/             # central/tenant connection and transaction ports
│   ├── errors/               # AppError, validation/error response mapping
│   ├── audit/                # append-only audit event writer
│   ├── events/               # outbox, relay, envelope.rs (envelope v1), catalog.rs (katalog event), idempotency, dead_letters.rs
│   ├── files/                # secure object references and retention
│   ├── notifications/        # delivery/retry/DLQ
│   └── pagination/           # shared pagination primitives
├── domains/
│   ├── employees/
│   │   ├── mod.rs
│   │   ├── delivery/http/    # handlers, request/response DTOs
│   │   ├── application/     # services/use cases/commands
│   │   ├── domain/           # entities, value objects, policies, repository ports
│   │   ├── infrastructure/  # PostgreSQL repositories, mappers
│   │   └── tests/
│   ├── organization/
│   ├── attendance/
│   ├── leave/
│   ├── overtime/
│   ├── approvals/
│   ├── payroll/
│   ├── reimbursement/
│   ├── cash_advance/
│   ├── earned_wage/
│   ├── ats/
│   ├── performance/
│   ├── lms/
│   ├── analytics/
│   ├── integrations/
│   └── statutory/
└── testing/
crates/
└── attendance-connector/     # binari terpisah di komputer kantor; tidak memakai kode domain
```

### 3.1 Domain module contract

Contoh domain employee:

```text
domains/employees/
├── delivery/http/
│   ├── handlers.rs
│   ├── requests.rs
│   └── responses.rs
├── application/
│   ├── services/
│   │   ├── create_employee.rs
│   │   ├── update_employee.rs
│   │   ├── import_employees.rs
│   │   ├── export_employees.rs
│   │   └── link_account.rs
│   ├── commands.rs
│   └── ports.rs
├── domain/
│   ├── employee.rs
│   ├── employment.rs
│   ├── policies.rs
│   ├── errors.rs
│   └── repositories.rs
├── infrastructure/
│   ├── postgres_employee_repository.rs
│   ├── postgres_document_repository.rs
│   └── mappers.rs
└── tests/
    ├── service_tests.rs
    └── repository_tests.rs
```

Rules:

- `delivery/http` tidak membuat query dan tidak menjalankan business transaction.
- `application/services` tidak mengembalikan Inertia `Page`; gunakan output DTO/use-case result.
- `domain` tidak mengimpor `laravel::http`, `laravel::inertia`, `sso_sas`, atau PostgreSQL driver.
- `domain/repositories.rs` berisi trait/port; `infrastructure` mengimplementasikannya.
- Model framework/ORM boleh dipakai di infrastructure mapper, bukan sebagai contract frontend atau domain policy.
- Service menjadi tempat unit-of-work: repository write + audit + outbox berada dalam transaction yang sama jika database mendukung.
- Repository method harus spesifik, misalnya `find_scoped`, `list_page`, `save`, `find_by_employee_number`; hindari `Repository::query(&str)`.

### 3.1.1 Domain analytics (Task 010)

`analytics` memakai kontrak §3.1 dan menambah dua hal. Katalog metrik adalah **kode** (`domain/metrics.rs`: kunci, versi, rumus tertulis, dataset sumber, kelas, sensitivitas, lingkup minimum, pemilik bawaan menurut peran bisnis); yang disimpan per tenant hanyalah keputusan klien atas katalog itu (sertifikasi terikat versi, pengaturan). Angka berasal dari domain lain hanya lewat satu jalur baca: tiap domain sumber menerbitkan use case `share_figures` di akar `mod.rs`-nya, dan `analytics` mengimplementasikan port `Feeds` miliknya di berkas datar `infrastructure/<domain>_feed.rs` yang hanya memanggil akar domain sumber itu.

```text
domains/analytics/
├── application/
│   ├── services/
│   │   ├── get_started.rs            # daftar "Mulai di sini"
│   │   ├── manage_catalog.rs         # katalog per tenant, sertifikasi, pemilik, pensiun, pengaturan
│   │   ├── manage_reports.rs         # K5: simpan (versi baru tak berubah), bagikan, arsipkan, buka laporan khusus
│   │   ├── run_reports.rs            # K6: pratinjau, antre, jalankan, buka, dan bersihkan keluaran run laporan
│   │   ├── export_reports.rs         # K7: ajukan, setujui/tolak, cabut, dan unduh ekspor laporan (grant sekali pakai di atas `export_requests`)
│   │   ├── read_export_log.rs        # K8: log ekspor (baca saja): `export_requests` + audit kategori `export`, temuan "belum melalui gerbang"
│   │   ├── read_trail.rs             # K9: pembaca jejak audit (baca saja): `search` berhalaman, `chain` per `correlation_id`; semua lewat `mask`
│   │   ├── govern_audit.rs           # K9: `correct`, `set_retention`, `place_hold`, `release_hold`, `disposable_report`; tidak pernah menghapus baris audit
│   │   ├── scan_access.rs            # K10: `scan` (satu jendela per tenant, idempoten), `findings`, `acknowledge`, `dismiss`; hanya membaca `audit_events`
│   │   ├── audit_privileges.rs       # K10: `report`: siapa memegang izin sensitif, lewat peran atau hibah langsung, dan sejak kapan bila tercatat
│   │   ├── derive_audience.rs        # lingkup pembaca, diturunkan server dari izin dan hibah
│   │   ├── read_dataset.rs           # membungkus feed dengan lingkup, lantai, filter, dan batas baris
│   │   └── compute_metrics.rs        # rumus per metrik: fungsi murni atas baris dataset
│   ├── commands.rs
│   ├── jobs.rs                       # K6: job `analytics:run-report` dan perintah terjadwal `analytics:purge-outputs`; K10: perintah terjadwal `analytics:scan-access` (tiap 15 menit) dan job per tenant `analytics:scan-tenant`
│   └── ports.rs                      # Journal, Holders (K1); Feeds, Audiences (K2); Definitions (K5); Runs, Outputs, Accounts (K6); Grants, Team (K7); Trail (K8); Governance, Viewers (K9); Anomalies (K10)
├── domain/
│   ├── audience.rs, certification.rs, metrics.rs, settings.rs
│   ├── dataset.rs, lineage.rs, privacy.rs   # K2: spesifikasi dataset, baris, filter; garis sumber; ambang privasi
│   ├── report.rs, fields.rs, datasets.rs    # K5: ReportSpec dan validasinya; klasifikasi bidang; allowlist per dataset
│   ├── run.rs                               # K6: RunKind, RunStatus dan transisi sahnya, RunParams, lingkup efektif, alasan gagal; bentuk tabel hasil
│   ├── export.rs                            # K7: kelas ekspor → aturan gerbang, keadaan grant, jam kerja, alasan penolakan
│   ├── taxonomy.rs                          # K8: kategori audit dari nama aksi, label Indonesia, daftar sensitif (salinan literal), objek dari subjek
│   ├── export_log.rs                        # K8: bentuk entri log ekspor dan aturan temuan "belum melalui gerbang"
│   ├── trail.rs                             # K9: `TrailFilter`, `Entry`, `Viewer`, `mask(baris, pembaca)`: apa yang tampil dari satu baris audit
│   ├── governance.rs                        # K9: aturan retensi (batas bawah 5 tahun), legal hold, catatan koreksi, laporan "dapat dibuang"
│   ├── anomaly.rs                           # K10: tujuh aturan anomali akses sebagai fungsi murni atas `&[AccessSample]`, ambang dan batasnya, tingkat keparahan, status temuan, bentuk laporan hak akses
│   ├── errors.rs, events.rs, policies.rs, repositories.rs
├── infrastructure/
│   ├── <domain>_feed.rs              # satu adapter per domain sumber (employees di K2; attendance, leave, overtime di K3; payroll, ats, performance, lms di K4)
│   ├── feeds.rs                      # melayani port Feeds: memilih adapter menurut nama dataset
│   ├── audiences.rs                  # lingkup pembaca dari izin, BranchGrant, atasan, kepala departemen
│   ├── permission_holders.rs          # pemegang izin dari tabel yang dikelola `shared/auth/access.rs`; K10: juga pemegang izin sensitif per peran dan per hibah langsung
│   ├── tenant_journal.rs
│   ├── postgres_certification_repository.rs, postgres_settings_repository.rs
│   ├── postgres_report_repository.rs  # K5: definisi dan versi laporan
│   ├── postgres_run_repository.rs     # K6: baris run (diklaim dengan kunci baris, tidak pernah dihapus)
│   ├── run_files.rs                   # K6: keluaran run di vault `tenants/<id>/analytics-runs` (K7: dibaca kembali untuk unduhan)
│   ├── postgres_grant_repository.rs   # K7: grant ekspor laporan, model sendiri atas tabel `export_requests` (selalu `kind = 'report'`)
│   ├── bell_team.rs                   # K7: bel untuk penyetuju dan pemegang `audit.view`
│   ├── postgres_audit_reader.rs       # K8: membaca `audit_events` dan `export_requests` (kedua jenis) untuk log ekspor; K9: pencarian berhalaman, rantai (audit + outbox + pengiriman), nama aktor dan karyawan; tanpa tulis
│   ├── postgres_governance_repository.rs  # K9: `audit_retention_rules`, `audit_legal_holds`, `audit_corrections`, dan laporan "dapat dibuang" (satu SELECT; tanpa DELETE)
│   ├── viewers.rs                     # K9: siapa yang boleh melihat nama karyawan di jejak (`employees.view` dan lingkupnya)
│   ├── postgres_anomaly_repository.rs # K10: membaca contoh akses dari `audit_events` (jendela waktu + indeks aksi, tanpa tulis ke audit) dan menyimpan `analytics_anomaly_findings`
│   ├── platform_accounts.rs           # K6: tenant menurut id publik dan pengguna menurut sub, untuk job
│   └── mappers.rs, records.rs
└── tests/
```

**Lingkup baca (K2).** Pemanggil tidak pernah menyebut lingkup. `Audiences` menurunkan `Audience` (`Company`, `Branches`, `Department`, `Team`, `Own`, paling luas lebih dulu) dan himpunan karyawan yang boleh dilihat dari izin pemegang dan data server (`BranchGrant`, kepala departemen, garis atasan hari ini); `read_dataset` memanggil feed di dalam `branch_access::within(himpunan ∩ batas request yang sedang berjalan)`, sehingga job dan API membaca dengan lingkup yang sama dengan halaman dan lingkup tidak pernah lebih luas dari yang sudah berlaku pada request. Tipe permintaan baca (`FeedQuery`: periode dan filter bertipe atas bidang allowlist dataset) tidak punya tempat untuk tenant atau cabang; filter hanya mempersempit. Feed memakai `branch_access::sees` seperti semua daftar orang lain.

**Dataset uang dan penilaian (K4).** Uang tidak dihitung ulang di `analytics`: `payroll::share_figures` membaca snapshot `Final` periode yang berstatus terkunci, diserahkan, atau diakui, dan hanya itu (periode yang masih pratinjau atau sedang dibuka kembali tidak dibaca, jadi tidak ada simulasi hidup di dasbor); tiap baris membawa versi periode dan id snapshot untuk garis sumber. Dataset berlantai `Company` (payroll, rekrutmen) hanya terbuka bagi lingkup perusahaan. `ats.*` tidak memuat nama, kontak, atau pengenal kandidat; `performance.results` hanya dari siklus `Published`/`Closed` lewat `approved_results`.

**Laporan khusus (K5).** Laporan adalah **definisi** (`analytics_report_definitions`: nama, pemilik, `visibility` `private | shared`, `archived_at`) dengan **versi tak berubah** (`analytics_report_versions`: dataset, bidang, filter, pengelompokan, agregasi, urutan, retensi keluaran; tanpa jadwal). Mengubah isi laporan menambah versi, tidak menimpa; versi yang sudah ada tidak pernah ditulis ulang, sehingga run yang menunjuk versinya (K6) tetap dapat diaudit. Apa yang boleh dipilih ditetapkan **allowlist per dataset** (`domain/datasets.rs`): daftar eksplisit nama bidang yang dikenal `DatasetSpec` dan tidak berisi pengenal teknis; klasifikasinya diambil dari `DatasetSpec` yang sama (satu sumber), hanya `internal`, `confidential`, dan `sensitive` yang ada sebagai tipe, jadi bidang `restricted` (NIK, NPWP, BPJS, rekening, gaji pokok) tidak punya tempat di tipe maupun di daftar. `validate(spec, dataset)` (`domain/report.rs`) menolak bidang di luar allowlist, filter yang jenis nilainya tidak sesuai jenis bidang (tanggal untuk bidang enum), himpunan lebih dari 200 nilai, dan susunan yang tidak utuh. Permintaan bertipe (`delivery/http/requests.rs`) memakai `deny_unknown_fields`: `tenant_id`, `branch_ids`, dan sejenisnya dari klien tidak punya tempat untuk masuk. Kelas laporan = kelas tertinggi dari bidang yang disentuhnya (dipilih, dikelompokkan, diagregasi, atau disaring); K7 memakainya untuk kelas ekspor. Laporan `private` hanya terlihat dan dapat diubah pemiliknya (milik orang lain dan milik tenant lain sama-sama "tidak ada"); `shared` hanya dibuat dan dipertahankan pemegang `analytics.manage`, yang ditanyakan use case kepada port `Holders` (diturunkan server), bukan dari masukan pemanggil. Tidak ada rute atau halaman di K5; `requests.rs` dan `responses.rs` hanya memuat bentuk bertipe untuk K6 dan K17.

**Menjalankan laporan (K6).** Menjalankan laporan adalah baris sendiri (`analytics_report_runs`: id publik acak, definisi dan versi yang dijalankan, jenis `preview | run`, status `queued → running → succeeded | failed`, `succeeded → expired`, pemohon, parameter dari klien, lingkup efektif, garis sumber, berkas keluaran dan kedaluwarsanya, alasan gagal, `correlation_id`) yang tidak pernah dihapus. **Pratinjau** (`run_reports::preview`) berjalan sinkron di permintaan, paling banyak 50 baris, tanpa berkas, dan tetap meninggalkan baris run. **Run** diantre (`run_reports::enqueue`) dan dikerjakan job `analytics:run-report` (`application/jobs.rs`) yang membawa `tenant_public_id`, `correlation_id`, `requested_by_sub`, id run, dan kunci idempotensi `run:<id>`; `run_reports::execute` mengklaim barisnya dengan kunci baris (run yang sudah tidak `queued` tidak dikerjakan lagi, jadi job yang jalan dua kali menghasilkan satu keluaran). **Lingkup tidak pernah dibawa antrean, apalagi klien**: `execute` dan `preview` sama-sama memanggil `derive_audience` saat itu juga, jadi izin yang dicabut di antara antre dan jalan membuat run `failed` ("tidak berhak") tanpa berkas; filter dari klien hanya dapat menambah syarat (`lingkup server ∧ filter laporan ∧ filter klien`) dan bidangnya tidak boleh lebih sensitif dari laporannya. Versi tersimpan divalidasi ulang terhadap allowlist saat dijalankan; laporan pada dataset yang menjadi sumber metrik berkelas payroll ditolak selama metrik itu belum tersertifikasi pada versinya; selain itu laporan dijalankan dan diberi label `uncertified` bila ada metrik pada dataset itu yang belum tersertifikasi (metrik legal ikut berlabel, tidak menolak, karena datasetnya sama dengan daftar karyawan biasa); garis sumber mencatat dataset, `as_of`, versi tiap metrik pada dataset itu, dan id snapshot payroll yang terbaca. Keluaran adalah CSV (`safe_cell`) yang disimpan lewat port `Outputs` ke vault `shared/files` dan kedaluwarsa menurut yang terkecil antara `retain_days` laporan dan pengaturan retensi tenant; perintah terjadwal `analytics:purge-outputs` (harian) menghapus berkasnya dan menandai run `expired`, tidak pernah menghapus barisnya. Pesan gagal adalah kalimat tetap (tidak pernah teks galat mentah), sehingga tidak memuat nama dataset atau baris tenant lain. Tiap run, berhasil atau gagal, menulis audit `analytics.report_run` (id run, id laporan, versi, dataset, jenis, status, jumlah baris; tanpa nilai dan tanpa filter). Hanya pemohon yang dapat membuka run-nya (milik orang lain dan milik tenant lain sama-sama 404). Rute: `POST /api/v1/hrms/reports/{report}/runs` (`Idempotency-Key` wajib; menjawab `202` dengan id run, ulangan mendapat jawaban yang sama) dan `GET /api/v1/hrms/reports/{report}/runs/{run}`, resource `report_runs` (`store`, `show`) di balik `resolve_bearer_workspace` dan throttle; unduhan berkas bergerbang ekspor datang di K7.

**Ekspor sensitif (K7).** Ekspor berkas laporan dibangun **di atas `export_requests`**, bukan tabel yang sejajar: tabel itu mendapat kolom `kind` (`identity` bagi semua baris lama, `report`), `report_run_id`, `classification`, `watermark`, `max_downloads` (bawaan 1), `download_count`, `revoked_at`, dan `alerted_at`; baris laporan memakai kolom lama yang sama (pengaju, keperluan, format, keputusan, penyetuju, `expires_at`). Alur ekspor identitas di `employees` **tidak berubah perilakunya**; yang ditambah hanyalah syarat `kind = 'identity'` pada tiap kueri repositorinya (`postgres_export_repository.rs`), supaya baris laporan tidak tampil di halaman identitas dan tidak dapat diputuskan atau diunduh lewat jalur identitas. `analytics` memiliki repositori sendiri (`postgres_grant_repository.rs`, port `Grants`) dengan model sendiri atas tabel yang sama dan selalu menyaring `kind = 'report'`; ia tidak memanggil kode `employees`, hanya menyalin **aturannya**. Layanan `export_reports.rs` hanya menerima run milik pengaju sendiri yang `succeeded` dan masih berberkas, menghitung kelas dari versi laporan yang dijalankan (`class_of`), dan menerapkan tabel D5 (`domain/export.rs`): `internal` tanpa keperluan dan persetujuan (grant langsung disetujui, tetap tercatat); `confidential` butuh `analytics.export` dan keperluan, persetujuan hanya bila pengaturan tenant `confidential_needs_approval` menyala; `sensitive` butuh `analytics.export`, keperluan, dan persetujuan orang lain yang memegang `employees.sensitive` dan `analytics.export` (pemegang izin dibaca dari port `Holders`, tidak dari masukan). **Grant** berlaku 24 jam sejak disetujui dan **sekali pakai** (`max_downloads` = 1): unduhan mengklaim grant dengan satu `UPDATE ... WHERE download_count < max_downloads AND revoked_at IS NULL AND expires_at >= sekarang`, dalam transaksi yang sama dengan baris audit `analytics.report_export_downloaded`, sehingga tidak ada audit berarti tidak ada berkas, dan dua unduhan bersamaan tidak keduanya lolos. Saat unduh, grant pengaju yang akunnya disuspend, dihapus, atau dicabut dari tenant, atau yang sudah tidak memegang izin yang diminta kelasnya, **ditolak** (grant hanya berlaku selama pengajunya masih berhak); run yang berkasnya sudah dibersihkan juga ditolak. Tiap penolakan atas grant yang ditemukan menulis `analytics.report_export_refused` dengan alasan (tanpa nilai); grant milik orang lain dan milik tenant lain sama-sama 404. Pencabutan dilakukan penyetuju atau pemegang `audit.manage` sebelum grant terpakai. Berkas yang diserahkan adalah **salinan keluaran run dengan watermark** (`shared/files/watermark.rs`): baris pemberitahuan di kepala CSV, properti dokumen dan lembar kedua di XLSX, dan baris pemberitahuan di tiap halaman PDF, semuanya memuat nama, surel, waktu setempat tenant, keperluan, id run, dan token acak yang sama dengan `export_requests.watermark`. Bel (`Team`, `bell_team.rs`) memberi tahu penyetuju saat ada permintaan menunggu, pengaju saat diputuskan, dan pemegang `audit.view` saat grant kelas `sensitive` diunduh, saat unduhan kedua ditolak, dan saat kelas `confidential` ke atas diunduh di luar jam kerja tenant (07.00 sampai 19.00); `alerted_at` mencatat peringatan pertama. Rute (API bearer, di balik `resolve_bearer_workspace`): `POST /api/v1/hrms/reports/{report}/runs/{run}/exports` dan `PUT .../exports/{export}` (`Idempotency-Key` wajib; jawabannya tidak memuat baris orang), dan `GET .../exports/{export}/file` (tanpa kunci idempotensi karena sekali pakai); resource `report_exports` (`store`, `update`, `show`).

**Pembaca jejak audit dan tata kelola (K9).** Pembaca (`read_trail`, izin `audit.view`, ditanyakan use case ke port `Holders`) menyaring `audit_events` menurut aktor, aksi, kategori (diturunkan taksonomi menjadi daftar aksi), objek (`kind:id`), rentang waktu, dan `correlation_id`, terbaru lebih dulu, berhalaman dengan kursor `before` (id; jawaban memuat `next`), 1 sampai 200 baris (bawaan 50). **Setiap baris yang keluar lewat `domain/trail.rs::mask`**: aktor sebagai nama dari `users` (atau `sub` bila akunnya hilang), aksi berlabel dan berkategori, objek karyawan sebagai **nomor karyawan** (nama hanya bila pembaca memegang `employees.view` dan karyawannya terlihat oleh lingkupnya), `meta` hanya **kunci yang diizinkan taksonomi** untuk aksi itu (`taxonomy::meta_keys`; aksi yang tidak dikenal menyembunyikan seluruh `meta`; nilai hanya skalar pendek atau daftar skalar), `before_hash`/`after_hash` terpotong delapan karakter tanpa nilai. `chain` menampilkan satu `correlation_id` utuh: baris audit (paling banyak 200, tertua dulu), event outbox (`shared/events::by_correlation`, tanpa `payload`), dan pengiriman (`integrations::share_figures::deliveries_of`, tanpa isi dan tanpa teks galat). Membaca jejak **tidak** menulis audit sendiri (D9 hanya meminta tujuan pada akses yang memintanya; menulis satu baris per pencarian melipatgandakan jejak, risiko 6); keputusan itu dapat diubah pemilik. **Tata kelola** (`govern_audit`, izin `audit.manage`): `correct` menambah satu baris `audit_corrections` (`annotation` atau `supersedes`, alasan wajib 1 sampai 500 karakter) dan menulis `audit.correction_recorded` (id, jenis; tanpa alasan) dalam satu transaksi; baris audit asli tidak disentuh. `set_retention` menyimpan tahun per kategori (**minimum 5**, maksimum 50; dijaga use case dan `CHECK` di tabel) dan menulis `audit.retention_set`; kategori tanpa aturan **tidak pernah** dinyatakan dapat dibuang. `place_hold` (lingkup objek, aktor, atau rentang waktu; alasan wajib) menulis `audit.legal_hold_placed`; `release_hold` (alasan wajib, hanya hold yang masih berlaku) menulis `audit.legal_hold_released`. `disposable_report` (izin `audit.view`) menghitung per kategori dan bulan baris yang lebih tua dari masa simpan dan tidak tertahan hold yang berlaku, dengan satu `SELECT`; **aplikasi tidak memiliki jalur yang menghapus baris audit** (tes memindai sumber `analytics` dan `shared/audit`); pelepasan fisik adalah prosedur DBA yang ditulis di K21. Tabel `audit_corrections` append-only (trigger menolak `UPDATE`, `DELETE`, `TRUNCATE`); `audit_legal_holds` menolak `DELETE` dan `TRUNCATE`, dan `UPDATE` hanya untuk melepas hold yang masih berlaku (trigger membandingkan semua kolom lain); `audit_retention_rules` tabel biasa (perubahannya tercatat di audit). Peran runtime tidak memiliki tabel dan tidak dapat mencabut trigger. Belum ada rute atau halaman: handler `audit_trails`, `audit_corrections`, `audit_retention_rules`, `audit_legal_holds`, dan `audit_disposables` menunggu K18.

**Anomali akses dan audit hak akses (K10).** Perintah `analytics:scan-access` (terjadwal tiap 15 menit, seperti `analytics:purge-outputs`) menurunkan daftar tenant sendiri dan mengantre satu job `analytics:scan-tenant` per tenant; job hanya membawa `tenant_public_id`, `correlation_id`, dan kunci idempotensi, lalu menurunkan lingkupnya sendiri saat jalan (`scan_access::scan`). Satu pemindaian membaca **hanya** `audit_events` dalam jendela 25 jam yang berakhir pada saat itu, lewat batas id (baris terakhir yang lebih tua dari jendela, dicari dari ujung `id`) dan indeks `(tenant_id, action, id)` untuk daftar aksi akses, ekspor, penolakan dan `access.updated` yang diturunkan taksonomi; ia **tidak menulis audit** per akses yang dibaca dan tidak menyentuh retensi atau legal hold. Tujuh aturan adalah fungsi murni di `domain/anomaly.rs` atas `&[AccessSample]`: lonjakan (30 baris akses/ekspor satu aktor dalam 10 menit), cakupan (50 karyawan berbeda dalam satu hari menurut zona tenant), ekspor sensitif di luar jam kerja zona tenant (`export::after_hours`), ekspor pertama seumur hidup aktor, akses oleh akun yang ditangguhkan atau sudah keluar, tiga penolakan dalam satu jam, dan hibah izin `audit.*`/`employees.sensitive`/`analytics.export` (langsung atau lewat peran) diikuti ekspor oleh penerimanya dalam 24 jam. Ambang lonjakan, cakupan, dan penolakan dapat ditimpa per tenant dalam batas (kolom nullable di `analytics_settings`; nilai di luar batas dijepit saat dibaca); jendela waktunya tetap. Temuan disimpan di `analytics_anomaly_findings`, satu per `(tenant, aturan, aktor, jendela)` (`INSERT` di bawah kunci tenant dan indeks unik: memindai jendela yang sama dua kali tidak menambah baris), dengan bukti berupa id baris audit (paling banyak 50), jumlah, tingkat (`low | medium | high`), status `open | acknowledged | dismissed`, dan catatan. Temuan baru bertingkat `high` mengirim bel lewat `Team` bersama **hanya** ke pemegang `audit.view` selain aktornya (tanpa penerima: `stuck`); `acknowledge` dan `dismiss` wajib bercatatan 1 sampai 500 karakter, butuh `audit.manage`, hanya untuk temuan `open`, dan menulis `analytics.anomaly_acknowledged` atau `analytics.anomaly_dismissed` (id temuan dan aturan; tanpa catatan) dalam satu transaksi. `audit_privileges::report` (izin `audit.view`) mendaftar pemegang izin sensitif (`permissions.manage`, `employees.sensitive`, `employees.export`, `payroll.*`, `analytics.export`, `audit.*`, `integrations.manage`, diambil dari konstanta `shared::auth::access::permission`; daftarnya dipegang lapisan aplikasi (`audit_privileges::SENSITIVE_PERMISSIONS`, `scan_access::WATCHED`) dan diberikan ke fungsi domain sebagai argumen, karena `domain/` tidak boleh mengimpor `shared::auth`) per izin, dengan jalurnya (peran, hibah langsung, atau administrator platform) dan sejak kapan bila tercatat di baris `access.updated`; dibaca lewat fungsi publik `shared/auth/access.rs` (`holders_anywhere`, `roles`, `direct_permissions`, `role_permissions`), jadi tenant lain tidak muncul. Belum ada rute atau halaman (K18).

Arah dependensi hanya satu: `analytics → domain sumber` (`employees`, `attendance`, `leave`, `overtime`, `payroll`, `ats`, `performance`, `lms`). Tidak ada domain yang mengimpor `analytics`; `a_domain_reaches_another_only_through_its_root` dan `domains_do_not_depend_on_each_other_in_a_circle` menjaganya.

### 3.1.2 Domain integrations: langganan webhook keluar (K12)

```text
domains/integrations/
├── delivery/http/{handlers,requests,responses}.rs   # K12: handler langganan, aktivasi, putar rahasia, kirim ulang (tanpa rute; K19)
├── application/
│   ├── services/
│   │   ├── manage_endpoint.rs, deliver_events.rs     # akuntansi (tidak berubah)
│   │   ├── manage_subscriptions.rs                   # K12: daftar, buat, ubah, aktifkan/nonaktifkan, putar rahasia
│   │   └── deliver_webhooks.rs                       # K12: fan-out satu event, kirim yang jatuh tempo, kirim ulang
│   ├── commands.rs, ports.rs                         # ports.rs K12: WebhookPorts, Sender, Operators, Variables
│   └── jobs.rs                                       # K12: perintah terjadwal `integrations:deliver-webhooks` (tiap menit)
├── domain/
│   ├── patterns.rs                                   # K12: pola event, pencocokan, cakupan kelas
│   ├── secret_ref.rs                                 # K12: `SecretRef::{Sealed, Env}`, awalan `HRMS_INTEGRATION_`, panjang
│   ├── subscription.rs, webhook_delivery.rs          # K12
│   └── errors.rs, events.rs, policies.rs, repositories.rs, ...
├── infrastructure/
│   ├── postgres_subscription_repository.rs           # K12: `integration_subscriptions`
│   ├── postgres_webhook_delivery_repository.rs       # K12: `webhook_deliveries`
│   ├── webhook_sender.rs                             # K12: `Sender` di atas `SignedHttp`
│   ├── webhook_operators.rs                          # K12: siapa memegang `integrations.manage` company-wide
│   ├── process_variables.rs                          # K12: membaca variabel `HRMS_INTEGRATION_*` dari lingkungan proses
│   └── registered_fanout.rs                          # K12: mengimplementasikan `shared/events::Fanout`; didaftarkan di `src/app.rs`
└── tests/                                            # K12: subscription_tests.rs, webhook_delivery_tests.rs
```

**Langganan webhook keluar (K12).** Seorang pemegang `integrations.manage` se-perusahaan mendaftarkan penerima (`integration_subscriptions`: nama, alamat, daftar pola event, referensi rahasia, aktif, pembuat, kegagalan beruntun), paling banyak 20 per tenant. **Pola** hanya `*`, nama persis yang ada di katalog, atau `hrms.<domain>.*` (tepat satu ruas aksi beserta versinya, tidak menembus titik); `*` hanya diterima bila pengirim menyatakan setuju mengirim semuanya (event keuangan, pribadi, dan teks bebas yang tercatat ikut terkirim). **Referensi rahasia** (D14): `sealed` (terenkripsi `APP_KEY`, tidak pernah dibaca kembali) atau `env:HRMS_INTEGRATION_<NAMA>`; awalan diperiksa saat simpan dan saat kirim, rahasia paling sedikit 24 karakter; putar rahasia menyimpan yang lama 24 jam untuk header `x-hrms-signature-previous`.

**Fan-out.** `shared/events` mendefinisikan port `Fanout` dan `relay` memanggilnya untuk tiap event yang belum disebar (`outbox_events.fanned_out_at`), terlepas dari pengiriman ke `HRMS_WEBHOOK_URL`: penerima global yang mati atau tidak diset tidak menahan langganan, dan arti `published_at` tidak berubah. Pengiriman tiap langganan yang cocok (`webhook_deliveries`, unik `(subscription_id, event_id)`, badan envelope disimpan) dibuat **dalam transaksi yang sama** dengan penandaan `fanned_out_at`. Langganan hanya menerima event sesudah ia dibuat atau diaktifkan (`receives_after` = id outbox terbaru saat itu). `integrations:deliver-webhooks` mengirim per langganan (paling banyak 20 jatuh tempo per langganan per putaran; penerima yang diam hanya menghabiskan satu percobaan per putaran), jeda 1, 5, 30, 120, 720 menit, 6 percobaan, lalu `failed`.

### 3.1.3 Domain integrations: inbox dan webhook masuk async (K13)

```text
domains/integrations/
├── delivery/http/handlers.rs                         # K13: `inbound_webhooks::store` (menggantikan `employees::signature_webhooks`)
├── application/
│   ├── services/
│   │   ├── receive_webhook.rs                        # K13: periksa, simpan satu baris inbox, antrekan
│   │   └── process_inbox.rs                          # K13: klaim, serahkan ke konsumen, coba ulang, `dead`
│   ├── ports.rs                                      # K13: `InboundConsumer`, `Consumers`, `InboxPorts`
│   └── jobs.rs                                       # K13: job `integrations:process-inbox-event` dan perintah `integrations:process-inbox` (tiap menit)
├── domain/
│   └── inbox.rs                                      # K13: tanda tangan dan cap waktu, status, jeda coba ulang, penyamaran galat
├── infrastructure/
│   ├── postgres_inbox_repository.rs                  # K13: `inbox_events`
│   └── registered_consumers.rs                       # K13: konsumen yang didaftarkan `src/app.rs`
└── tests/                                            # K13: inbox_tests.rs

domains/employees/infrastructure/esign_consumer.rs    # K13: konsumen `esign`, mengimplementasikan `integrations::InboundConsumer`
```

**Webhook masuk async (K13, D15).** `POST /api/v1/hrms/integrations/webhooks/{provider}` (tanpa sign-in, throttle 60/menit bucket `esign`, badan paling besar 2 MB bawaan framework) ditangani `integrations`. Urutan pemeriksaan sama dengan sebelumnya: penyedia tak dikenal atau konsumen tanpa rahasia `404`; tanda tangan HMAC atas `timestamp.event_id.body` (dibandingkan waktu-tetap) dan cap waktu dalam 300 detik, selain itu `401`; event tak dikenal, `event_id` kosong atau lebih dari 120 karakter `422`; organisasi yang disebut **badan bertanda tangan** tidak dikenal `404`. Semua penolakan itu **tidak menulis baris apa pun**. Yang lolos ditulis sebagai satu baris `inbox_events` (badan tersegel `APP_KEY`; unik `(tenant_id, consumer, event_id)`), lalu `202 {"status":"accepted"}`; kiriman ulang `event_id` yang sama `200 {"status":"duplicate"}`. Sesudah tersimpan diantrekan `ProcessInboxJob` (membawa `tenant_public_id`, `correlation_id`, id baris, kunci idempotensi; pelakunya sistem); antrean yang menolak tidak menggagalkan jawaban karena `integrations:process-inbox` (tiap menit) mengambil semua yang jatuh tempo. Pemrosesan mengklaim baris secara compare-and-set pada `status` dan `attempts` dengan sewa 5 menit, lalu memanggil **konsumen terdaftar** menurut nama. Konsumen `esign` (`employees`) memanggil `manage_signatures::reported`: surat karyawan lewat `receive`, selainnya lewat `OtherSignatures` ke `ats`; `signature_events` tetap menjadi dedup di dalam konsumen itu, sehingga percobaan sesudah gangguan tidak menghasilkan efek kedua. Hasil (`applied | duplicate | ignored`) dicatat di baris. Referensi yang tidak dikenal siapa pun dan galat dicoba lagi sesudah 1, 5, 30, dan 120 menit, lalu `dead` (audit `integrations.inbox_dead`; diputar ulang atau dibuang lewat DLQ, §3.1.4). Teks galat yang disimpan adalah kalimat tetap; galat yang ditulis ke log disamarkan dari isi badan.

### 3.1.4 Domain integrations: DLQ terpadu (K14)

```text
domains/integrations/
├── application/
│   ├── services/manage_dead_letters.rs               # K14: daftar, lihat bermasker, kirim ulang, buang, kirim ulang massal
│   └── ports.rs                                      # K14: `DeadLetters` (satu per sumber), `DeadLetterPorts`
├── domain/
│   └── dead_letter.rs                                # K14: `Source`, `DeadLetter`, `Masked` (masking menurut katalog event), batas
├── infrastructure/
│   ├── dead_letters_outbox.rs                        # K14: `outbox_events` lewat fungsi publik `shared/events`
│   ├── dead_letters_webhooks.rs                      # K14: `webhook_deliveries`
│   ├── dead_letters_accounting.rs                    # K14: `accounting_deliveries`
│   ├── dead_letters_inbox.rs                         # K14: `inbox_events` yang `dead`
│   ├── dead_letters_notifications.rs                 # K14: lewat fungsi publik `shared/notifications`
│   └── postgres_dead_letter_action_repository.rs     # K14: catatan buang (`dead_letter_actions`)
└── tests/                                            # K14: dead_letter_tests.rs

shared/events/dead_letters.rs                         # K14: `dead_letter_actions`, dan peristiwa outbox yang disisihkan
```

**DLQ terpadu (K14, D16).** Satu daftar membaca lima sumber **tanpa menyalinnya**: `outbox_events` dengan `failed_at`, `webhook_deliveries` `failed`, `accounting_deliveries` `failed`, `inbox_events` `dead`, dan `notification_deliveries` `failed`; yang terbaru gagal lebih dulu, paling banyak 200. Semua operasi butuh `integrations.manage` se-perusahaan, diperiksa di use case, dan setiap query terikat tenant aktif. **Isi ditampilkan bermasker** (`Masked` hanya bisa dibuat oleh fungsi masking): menolak-kecuali menurut katalog event. Kelas `operational` menampilkan nilai kunci yang dijanjikan katalog; kelas `personal` dan `financial` hanya pengenal (`id`, `*_id`, `*_ids` selain `leave_type_id`), versi, dan periode; kunci teks bebas (termasuk `reason` pada `cutoff_reopened.v1`), kunci yang tidak dijanjikan, nilai bersarang, dan seluruh isi event yang tidak ada di katalog (pengiriman akuntansi, webhook masuk) disembunyikan. Email notifikasi hanya menyebut jenis dan salurannya, tanpa judul atau penerima. Kolom galat adalah kalimat tetap yang ditulis pengirim, tanpa isi dan tanpa jawaban penerima.

**Kirim ulang** hanya untuk yang berstatus gagal (compare-and-set), dengan isi dan `event_id` yang sama dan percobaan dihitung dari awal; dua kali berturut-turut tetap satu pengiriman. Webhook dan akuntansi memakai use case kirim ulang yang sudah ada (beserta audit dan akibatnya). Baris inbox `dead` kembali menjadi `received` dan diproses `integrations:process-inbox`. **Buang** butuh alasan (1 sampai 500 karakter): barisnya ditandai (`discarded`, bukan dihapus) dan catatannya ditulis ke `dead_letter_actions`. Peristiwa outbox tidak diubah barisnya; catatan itulah tandanya, dan `outbox:retry`, `outbox:status`, serta daftar DLQ melewatinya. Kirim ulang massal: satu sumber, paling banyak 100 per panggilan. Tidak ada rute atau halaman (K19).

### 3.1.5 Domain integrations: rekonsiliasi event (K15)

```text
domains/integrations/
├── application/
│   ├── services/reconcile_events.rs                  # K15: `internal`, `against_list`, `redeliver_missing`, `runs`, `run`
│   └── ports.rs                                      # K15: `ReconciliationPorts`, `PublishedEvents`
├── domain/
│   └── reconciliation.rs                             # K15: `compare` (murni), `parse_ids`, `Window`, `Run`, batas
├── infrastructure/
│   ├── postgres_reconciliation_repository.rs         # K15: `reconciliation_runs`
│   └── published_events.rs                           # K15: membaca outbox lewat fungsi publik `shared/events`
└── tests/                                            # K15: reconciliation_tests.rs
```

**Rekonsiliasi (K15, D17).** Dua jenis, keduanya butuh `integrations.manage` se-perusahaan (diperiksa di use case) dan hanya membaca baris tenant aktif. **Internal**: untuk jendela waktu (`occurred_at`), tiap event outbox yang sudah disebar (`fanned_out_at`) harus punya pengiriman untuk tiap langganan aktif yang cocok dan menerimanya (`id > receives_after`); yang tidak punya adalah "yatim" dan dibuat saat itu juga lewat unik `(subscription_id, event_id)`, jadi mengulang run tidak membuat dua. **Eksternal**: operator mengunggah daftar `event_id` milik penerima untuk satu langganan aktif dan satu jendela (CSV atau xlsx satu kolom, paling banyak 50.000 baris, dibaca `shared/files/spreadsheet::read_table`); `compare(published, received)` (fungsi murni; huruf besar-kecil dan spasi disamakan) menghasilkan `diterima_kedua_pihak`, `kurang_di_penerima`, `tak_dikenal_di_hrms`, dan `duplikat`. ID yang bukan UUID menolak seluruh unggahan dengan laporan per baris; ID tak dikenal hanya dicatat sebagai yang diberikan operator (HRMS tidak membaca tenant lain, jadi tidak ada yang bocor). **Kirim ulang yang kurang** memakai `event_id` dan badan yang sama: pengiriman yang sudah ada (diterima atau gagal) dihidupkan lagi, yang belum ada dibuat, yang masih menunggu dibiarkan, yang dibuang orang tidak dihidupkan; satu pengiriman per langganan, penerima menyaring ganda lewat `event_id`, dan satu run hanya bisa dikirim ulang sekali. Run tersimpan di `reconciliation_runs` (jenis, langganan, jendela, operator, hitungan, daftar kurang dan tak dikenal). Rekonsiliasi akuntansi payroll tetap milik `payroll::reconcile_accounting` dan hanya **ditautkan** (`/payroll/reconciliation`); tidak ada kode pembanding baru untuknya. Tidak ada rute atau halaman (K19).

### 3.2 Cross-cutting tenancy rule

Route middleware memilih `Workspace`; service dipanggil di dalam `tenancy::run`. Repository tenant tidak menerima tenant dari body request, melainkan menerima `TenantScope` yang sudah diverifikasi. Repository central memakai port/connection central secara eksplisit.

**Tanggal dan jam setempat tenant.** `tenancy::run` juga membaca zona waktu tenant (`shared/tenancy/zone.rs`, tabel `tenant_settings`, bawaan `Asia/Jakarta`) dan menahannya selama pekerjaan berjalan. Semua tanggal bisnis diturunkan dari satu pintu itu (`tenancy::today()`, `tenancy::date_of(instant)`, `tenancy::stamp(instant)`), bukan dari `laravel::now().date()`; jam yang disimpan tetap UTC. Kecuali kontrak UTC yang disengaja (retensi, kunci idempoten, sidik), domain tidak memanggil `laravel::now().date()` untuk tanggal bisnis. Absensi tetap memakai zona tiap lokasi; zona tenant hanya cadangan (`Zone::fallback()`).

```text
HTTP request
  → SSO Verify + Workspace
  → TenantScope / permission context
  → domain handler
  → application service
  → repository port
  → tenant-scoped PostgreSQL repository
  → audit + outbox
```

Background job wajib membawa `tenant_public_id`, correlation ID, actor/subject bila ada, dan idempotency key. Job tidak boleh mengandalkan task-local context yang diwariskan otomatis.

## 4. Target frontend layout

```text
resources/js/
├── app.ts
├── shared/
│   ├── components/
│   │   ├── ui/               # shadcn-vue primitives only
│   │   ├── layout/           # AppLayout, StandaloneLayout, navigation
│   │   └── feedback/         # Notice, Error, Empty, Loading, ConfirmDialog
│   ├── composables/          # useTheme, useCsrfToken, usePagination, useAsyncState
│   ├── lib/                  # utils, labels, date/number formatting
│   ├── types/                # Auth, Tenant, Permission, shared API/error types
│   └── api/                  # generic request/error/correlation helpers
├── domains/
│   ├── employees/
│   │   ├── pages/            # Index, Create/Edit, Show, Imports
│   │   ├── components/       # EmployeeTable, EmployeeStats, EmployeeForm
│   │   ├── composables/      # useEmployeeFilters, useEmployeeActions
│   │   ├── api/              # employee request functions/route builders
│   │   ├── types/            # Employee, EmployeeFilters, EmployeeStatus
│   │   └── schemas/          # client display/form schemas only
│   ├── organization/
│   ├── attendance/
│   ├── leave/
│   ├── overtime/
│   ├── approvals/
│   ├── payroll/
│   ├── reimbursement/
│   ├── cash-advance/
│   ├── earned-wage/
│   ├── ats/
│   ├── performance/
│   ├── lms/
│   ├── analytics/
│   ├── integrations/
│   └── statutory/
└── pages/                    # optional app-level landing/error only
```

Rules:

- Domain page boleh memakai shared UI primitive, shared layout, shared auth type, dan shared utility.
- Domain page tidak mengimpor component/type dari domain lain secara langsung; gunakan shared contract atau domain event/page boundary.
- `components/ui` tidak boleh berisi employee/attendance/payroll business logic.
- Domain API client tidak menyimpan secret; session/auth tetap dikelola server/Inertia.
- Domain types dibedakan dari backend persistence model jika bentuk response berbeda.
- Route strings dan form field names sebaiknya dikelola domain `api/routes.ts` agar tidak tersebar di template.
- Loading, empty, error, permission denied, stale/pending state harus menjadi bagian page contract.

## 5. Domain ownership map

| Domain | Backend ownership | Frontend ownership | Primary contract |
|---|---|---|---|
| Platform/Tenancy | `shared/auth`, `shared/tenancy`, workspace | `shared/layout`, workspace/auth | SSO-AUTH + `/context` |
| Employees | employee aggregate, import/export, linking | employees pages/components/types/api | `/employees*` |
| Organization | department, position, reporting, effective history | organization pages/components | org graph/events |
| Attendance | punches, roster, geofence, correction | attendance pages/mobile flows | `/attendance/*` |
| Leave | policies, ledger, requests | leave pages/balance/calendar | `/time-off/*` |
| Overtime | rule/calculation/request | overtime pages/approval | `/overtime/*` |
| Approvals | workflow, delegation, actions | approval inbox/action cards | workflow contract |
| Payroll | cutoff, snapshot, export | payroll readiness/payslip | `/payroll-sync/*` |
| Reimbursement/Cash Advance | claim/loan/installment | ESS finance pages | domain APIs/events |
| Earned Wage | withdrawal, consent, policy, provider port, exposure | ESS withdrawal page, settings, exceptions, exposure report | `/earned-wage/*` |
| ATS/Onboarding | requisition (dan persetujuannya lewat `approvals`), candidate, pipeline tahap dan lamaran, wawancara, scorecard, talent pool, offer, konversi, tugas onboarding, laporan rekrutmen, catatan kanal dan biaya sumber, retensi dan permintaan data kandidat | recruiting/onboarding pages | ATS/integration events (`hrms.ats.*.v1`) |
| Performance/LMS | cycles/goals/reviews/courses | review/learning pages | domain APIs/events |
| Analytics/Integrations | katalog metrik (kode) dan sertifikasinya per tenant, pengaturan analytics, laporan, outbox/webhook/audit | dashboards/report builder/integration status | `/reports/*`, webhooks |

## 6. Mapping dari struktur saat ini

Migration dilakukan bertahap, tidak dengan big-bang rename.

| Current | Target | Aturan migrasi |
|---|---|---|
| `src/http/handlers/employees.rs` | `domains/employees/delivery/http/handlers.rs` | Sisakan parsing/auth/response mapping; pindahkan use case ke service. |
| `src/actions/employee_import.rs` | `domains/employees/application/services/import_employees.rs` | Pisahkan file parsing, validation policy, repository write, audit/outbox. |
| `src/actions/employee_export.rs` | `domains/employees/application/services/export_employees.rs` | Field allowlist/purpose/scope di service; serialization di infrastructure/presenter. |
| `src/actions/linking.rs` | `domains/employees/application/services/link_account.rs` | SSO/user lookup melalui repository ports; account event tetap shared integration. |
| `src/models/employee.rs` | `domains/employees/domain` + `infrastructure` | Pisahkan entity/value object dari ORM record dan form DTO. |
| `src/actions/access.rs` | `shared/auth` + domain policy | SSO app access shared; operational permission tetap domain capability. |
| `src/actions/audit.rs` | `shared/audit` | Audit writer generic; domain mengirim typed audit subject/action. |
| `src/http/workspace.rs` | `shared/tenancy/workspace.rs` | Workspace hanya context/authorization boundary. |
| `src/tenancy.rs` | `shared/tenancy/runtime.rs` | Runtime scoped connection tetap satu pintu. |
| `resources/js/pages/employees/*` | `resources/js/domains/employees/pages/*` | Pindahkan page dan update alias/import. |
| `resources/js/components/Employee*.vue` | `resources/js/domains/employees/components/*` | Jangan biarkan domain component di global components. |
| `resources/js/types/index.ts` | `shared/types` + `domains/*/types` | Auth/paginator shared; employee types domain-owned. |
| `resources/js/components/ui/*` | `shared/components/ui/*` | Tetap shared primitive; jangan dipindahkan ke domain. |

## 7. Testing dan quality gates

Backend setiap domain:

- domain policy unit tests tanpa framework/database;
- service tests dengan fake repository dan fake clock/event publisher;
- repository integration tests terhadap tenant PostgreSQL;
- handler/API tests untuk auth, scope, validation, error envelope, idempotency;
- isolation tests untuk tenant/company/branch dan background jobs.

Frontend setiap domain:

- typecheck dan build boundary;
- page/component tests untuk loading, empty, error, permission, mobile state;
- form validation and optimistic/pending state tests;
- route/API contract tests against OpenAPI;
- accessibility and responsive visual checks.

Lint rule architecture:

- handler tidak boleh mengimpor repository implementation langsung;
- domain tidak boleh mengimpor HTTP/Inertia/Vue/SSO client;
- frontend domain tidak boleh mengimpor file domain lain kecuali public contract;
- shared tidak boleh mengimpor domain;
- import cycle antar-domain harus ditolak;
- setiap domain mutation wajib memiliki audit decision dan event/idempotency decision.

## 8. Migration roadmap

1. Buat `shared` boundary dan `domains/employees` façade tanpa mengubah route URL.
2. Pindahkan employee types/components/pages frontend; pertahankan route Inertia yang sama.
3. Ekstrak `EmployeeRepository` dan `EmployeeService` dari handler dengan contract tests.
4. Pindahkan import/export/linking menjadi employee use case services.
5. Pisahkan shared auth/tenancy/audit dari domain employee.
6. Terapkan pola yang sama ke organization, attendance, leave, overtime, approval, payroll, dan domain berikutnya.
7. Tambahkan architecture lint/checklist pada setiap task dossier dan review dependency graph.
8. Hapus module lama hanya setelah caller graph kosong dan integration tests lulus.

## 9. Acceptance architecture

Arsitektur dianggap diterapkan jika:

- handler/controller domain tidak mengandung business transaction/query orchestration;
- setiap domain memiliki service use cases, repository port/implementation, DTO/mapper, tests, dan event/audit decision;
- frontend setiap domain memiliki pages, components, composables/api, types/schemas yang tidak tersebar global;
- shared layer hanya memuat cross-cutting concern;
- perubahan employee dapat ditelusuri end-to-end tanpa melompat acak antar folder;
- dependency/cycle check, backend tests, frontend typecheck/build, tenant isolation, dan API contract tests lulus.

## 10. Status penerapan (2026-12-14)

Struktur backend (§3) dan frontend (§4) sudah diterapkan, termasuk folder semua domain. Aturan struktur dan dependency dijalankan oleh `src/testing/architecture_tests.rs` dan `resources/js/architecture.test.ts`; berkas di luar pohon membuat tes gagal. §1 dan kolom "Current" pada §6 menggambarkan keadaan sebelum migrasi.

Domain yang berisi kode: `employees` (karyawan, identitas dan pembayaran, riwayat kepegawaian, aset, dokumen, tanda tangan dokumen, laporan, rekonsiliasi, import/export, tautan akun, akses login, izin, dan dataset angka `employees.roster` dan `employees.movements` lewat `share_figures` untuk `analytics`) `organization` (departemen, jabatan, garis atasan, delegasi, rute persetujuan, bagan dan laporan), `attendance` (lokasi, shift, roster, absen, koreksi, laporan, hari kerja dan libur, dan dataset angka `attendance.monthly` lewat `share_figures` untuk `analytics`), `leave` (jenis cuti, saldo, pengajuan, dan dataset angka `leave.balances` dan `leave.requests` lewat `share_figures` untuk `analytics`), `overtime` (pengajuan dan upah jam lembur, dan dataset angka `overtime.monthly` lewat `share_figures` untuk `analytics`), `approvals` (giliran persetujuan cuti dan lembur: atasan, kepala departemen, HR, Finance, dengan pemeriksaan dan riwayat), `reimbursement` (kategori, klaim, plafon, struk, persetujuan sebagian, usulan dari pembaca struk), `cash_advance` (kasbon, bunga flat, jadwal cicilan, aturan), `payroll` (gaji, simulasi, periode payroll yang dikunci dan diserahkan ke Finance, rincian gaji karyawan, laporan, selisih dengan pengakuan akuntansi, dan dataset angka `payroll.period_figures` dan `payroll.person_figures` lewat `share_figures` untuk `analytics`, hanya dari snapshot final periode yang dikunci), `integrations` (titik akuntansi tenant, pengiriman bertanda tangan dengan percobaan ulang, antrean gagal, panggilan keluar bertanda tangan, pembaca struk) `earned_wage` (penarikan upah lebih awal: aturan, persetujuan, batas, penyedia, pelunasan lewat payroll, eksposur) `statutory` (tarif BPJS, PPh 21, dan THR berlaku sejak tanggal tertentu, status BPJS dan pajak karyawan, peristiwa THR, data bukti potong) `analytics` (dashboard dan daftar Mulai di sini; Task 010 Fase K1: katalog 22 metrik dalam kode, sertifikasi per tenant terikat versi, pemilik metrik, pensiun metrik, dan pengaturan analytics; Fase K2: kontrak baca `Feeds`, lingkup `Audience` turunan server, ambang privasi, dan mesin metrik untuk dataset `employees`; Fase K3: dataset `attendance.monthly`, `leave.balances`, `leave.requests`, `overtime.monthly` dan metrik kehadiran, lembur, dan cuti; Fase K4: dataset `payroll.period_figures`, `payroll.person_figures`, `ats.requisitions`, `ats.pipeline`, `performance.goal_progress`, `performance.review_progress`, `performance.results`, `lms.enrollments` dan sisa metrik katalog; Fase K5: definisi laporan khusus berversi, allowlist bidang per dataset, dan validasi filter bertipe; Fase K6: run laporan dengan pratinjau sinkron, job `analytics:run-report`, keluaran CSV di vault dengan masa simpan, dan API `/reports/{report}/runs`; Fase K7: ekspor sensitif berupa grant sekali pakai di atas `export_requests`, dengan persetujuan, pencabutan, watermark, dan peringatan), dan `ats` (Fase A1: permintaan tenaga kerja dengan persetujuan dan kendali jumlah; Fase A2a: kandidat, persetujuan data, CV, dan impor; Fase A2b: pipeline per permintaan, wawancara, scorecard, dan talent pool; Fase A3: offer dengan persetujuan kedua di atas anggaran, surat, dan kedaluwarsa; Fase A4: konversi terkendali menjadi karyawan dan tugas onboarding; Fase A5: laporan rekrutmen, kanal publikasi dan biaya sumber, ubah jadwal dan pengingat scorecard, CV tanpa kontak, webhook offer, serta retensi data kandidat; dan dataset angka `ats.requisitions` dan `ats.pipeline` lewat `share_figures` untuk `analytics`, tanpa nama dan kontak kandidat), dan `performance` (Task 009 Fase P1: siklus, peserta, pustaka kompetensi, target KPI/OKR berjenjang dengan persetujuan atasan, check-in berbukti, dan pengingat; Fase P2: usulan rekan penilai, penilaian diri, atasan, dan 360 anonim, serta perhitungan skor; Fase P3: 1-on-1 atasan-bawahan dengan action item, umpan balik tiga kelas privasi, dan dinding kudos; Fase P4: komite dan kalibrasi skor, potensi dan 9-box, penerbitan hasil dengan pengakuan karyawan, hasil-disetujui untuk domain lain, dan laporan kinerja ber-CSV; dan dataset angka `performance.goal_progress`, `performance.review_progress`, `performance.results` lewat `share_figures` untuk `analytics`, hasil hanya dari siklus terbit atau ditutup). `lms` (Task 009 Fase L1: kursus, bab, materi, versi, penugasan manual dan aturan, pemutar, dan waktu belajar; Fase L2: bank soal, kuis per versi dan percobaannya, sertifikat PDF bernomor seri dengan masa berlaku dan penugasan ulang, pengingat dan eskalasi, serta laporan belajar ber-CSV; dan dataset angka `lms.enrollments` lewat `share_figures` untuk `analytics`). Domain lain baru kerangka kosong.

### Penjabaran dari rancangan

| Penjabaran | Alasan |
|---|---|
| Modul domain dideklarasikan seluruhnya di `domains/<domain>/mod.rs`; tidak ada `mod.rs` lain di bawahnya | Folder berisi persis yang digambar §3.1 |
| `handlers.rs` satu berkas, satu `pub mod` per resource | Tetap resource-oriented sesuai `AGENTS.md` |
| `employees` punya berkas di luar contoh §3.1 (`delete_employee`, `browse_employees`, `manage_access`, `manage_permissions`, `jobs`, adapter lain) | §3.1 adalah contoh; berkas ini berisi use case dan port nyata |
| Tes berada di `domains/<domain>/tests/` dan `shared/<modul>/tests/`, dikompilasi sebagai modul crate | Tes dekat dengan yang diuji; tidak ada `tests/` di root |
| `lib.rs` ada di samping `main.rs` | Diperlukan Rust |
| Penyetuju diberi tahu lewat `shared/notifications` (pemegang permission dicari di `shared/auth/access.rs`); tiap domain memanggilnya lewat port `Notices` miliknya | Satu cara mencari pemegang permission untuk semua domain |
| Lonceng notifikasi ada di `shared/notifications` dan halamannya `resources/js/pages/Notifications.vue` | Milik semua domain; domain menitipkan notifikasi lewat port-nya |
| Tanda tangan elektronik lewat port `SignatureProvider`; satu-satunya adapter `infrastructure/simulated_signatures.rs` (provider `simulasi`), yang bukan tanda tangan tersertifikasi dan diberi tanda itu di halaman | Penyedia tersertifikasi belum dipilih; adapter baru menggantikannya tanpa mengubah use case |
| Halaman domain punya entri `.vue` di `resources/js/pages/` | Framework (`component()` pada tes, preload di `app.html`) mencari halaman di sana |
| `#[job(name = "app::jobs::RevokeAccess")]` | Job yang sudah antre tetap dikenali |
| Paginator, `laravel::Result` dan derive `Enum` dipakai di layer domain | Tidak membawa HTTP, Inertia, SSO, atau driver database |
| `organization` tidak bergantung pada domain lain; data orang didapat lewat port `People` yang diimplementasikan `employees/infrastructure/org_people.rs` dan diikat di `src/app.rs` | Arah dependensi tetap satu: `employees` memakai `organization` |
| Perubahan kerja (jenis, cabang, atasan, persetujuan) tetap di `employees`; garis atasan milik `organization` | Persetujuan perubahan yang menyebut atasan menambah garis atasan dalam transaksi yang sama |
| Cabang dibaca dari `core.companies` dan `core.branches` (hanya `SELECT`, diberikan SSO-AUTH) | Master perusahaan dan cabang milik platform, tidak disalin |
| `attendance` memakai `organization` lewat akarnya (orang, atasan, rute); akun dan lonceng lewat port `Outreach`, berkas lewat port `PrivateFiles` | Arah dependensi tetap satu |
| Ketukan absen tidak pernah diubah; hasil harian dihitung dari ketukan, roster, dan koreksi yang disetujui | Riwayat utuh; koreksi tidak menimpa data asli |
| Enkripsi berkas pindah ke `shared/files/vault.rs` | Dipakai dokumen karyawan, selfie, dan bukti koreksi |
| Pembacaan `Idempotency-Key` pindah ke `shared/events/idempotency.rs` | API dua domain memakainya |
| `analytics/application/services/get_started.rs` membaca `employees`, `attendance`, dan `organization` lewat akarnya | Langkah memulai dihitung dari data ketiganya; tidak ada tabel baru |
| `analytics` membaca `employees` hanya lewat `employees::share_figures` (akar `mod.rs`) di `analytics/infrastructure/employees_feed.rs`; port `Feeds` dan `Audiences` milik `analytics`, dilayani `infrastructure/feeds.rs` dan `infrastructure/audiences.rs` (yang juga memakai `organization` lewat akarnya) dan diikat di `analytics::ports()`. `employees` tidak mengenal `analytics` | Satu arah: `analytics → domain sumber`; bila domain sumber yang mengimplementasikan trait milik `analytics`, tiap domain bergantung pada `analytics` dan `get_started` membuat lingkaran |
| `analytics` membaca `attendance`, `leave`, dan `overtime` hanya lewat `share_figures` di akar `mod.rs` masing-masing, di `analytics/infrastructure/{attendance,leave,overtime}_feed.rs` (berkas datar; `feeds.rs` memilih adapter dari awalan nama dataset). `attendance.monthly` dihitung dari `report_attendance::book` (satu per karyawan per bulan: hari terjadwal, hadir, terlambat, menit terlambat, mangkir, pengecualian; zona waktu tiap lokasi absensi, bukan zona tenant); `leave.balances` dan `leave.requests` dari buku besar dan pengajuan cuti tanpa alasan dan lampiran; `overtime.monthly` dari `request_overtime::lines` (menit dan menit berbobot; tanpa uang, karena upah dihitung `payroll` yang membaca `overtime`, sehingga biaya lembur datang dari snapshot payroll di K4). Tiap feed memanggil `branch_access::sees` untuk setiap karyawan | Satu arah, satu pintu masuk per domain sumber; angka metrik sama dengan laporan domain karena memakai fungsi yang sama; `overtime` tidak boleh mengimpor `payroll` (lingkaran) |
| `analytics` membaca `payroll`, `ats`, `performance`, dan `lms` hanya lewat `share_figures` di akar `mod.rs` masing-masing, di `analytics/infrastructure/{payroll,ats,performance,lms}_feed.rs` (berkas datar; arahnya tetap `analytics → domain sumber`, tidak ada domain sumber yang menyebut `analytics`). **Payroll hanya dari snapshot**: `payroll.period_figures` dan `payroll.person_figures` hanya memuat periode yang berstatus terkunci, diserahkan, atau diakui, dibaca dari snapshot `Final`-nya (bruto, neto, lembur, versi periode dan id snapshot); periode yang masih pratinjau (simulasi hidup), termasuk yang dibuka kembali, tidak pernah dibaca, dan angka lembur `overtime_cost` bersumber dari snapshot itu (`payroll.person_figures`), bukan dari `overtime`. `ats.pipeline` dan `ats.requisitions` tidak memuat nama, kontak, atau pengenal kandidat; `performance.results` hanya dari siklus `Published`/`Closed` lewat `approved_results`; `lms.enrollments` per karyawan per kursus (putaran terbaru) | Satu arah, satu pintu masuk per domain sumber; uang hanya dari yang sudah dikunci dan diserahkan ke Finance, sehingga dasbor dan laporan menunjuk snapshot yang sama; kandidat belum karyawan dan tidak punya hak atas analitik karyawan |
| `analytics` membaca pengiriman `integrations` untuk rantai satu `correlation_id` (K9) hanya lewat `integrations::share_figures::deliveries_of` (akar `mod.rs`), dan event outbox lewat `shared/events::by_correlation`; keduanya tanpa isi pesan dan tanpa teks galat | Satu arah `analytics → integrations`; rantai menunjukkan bahwa sesuatu terkirim dan bagaimana nasibnya, bukan apa yang dikirim |
| Lingkup baca diturunkan di server dari izin dan data (bukan dari masukan): `Company` bagi yang tanpa `BranchGrant` dan memegang `analytics.manage`, `analytics.export`, atau `employees.view`; `Branches` bagi pemegang `BranchGrant`; `Department` bagi kepala departemen (departemen itu dan di bawahnya); `Team` bagi atasan (bawahan langsung hari ini, garis utama); selain itu `Own`. Hanya yang terluas yang dipakai, tidak digabung. Pemegang `analytics.view` tanpa catatan karyawan yang masih bekerja membaca himpunan kosong | D3; "pemegang izin `company_wide` yang relevan" ditegaskan: `analytics.view` bukan `company_wide`, sehingga petugas HR dengan `employees.view` yang tidak dibatasi cabang tetap mendapat lingkup perusahaan |
| Lima izin Task 010: `analytics.view`, `analytics.manage`, `analytics.export`, `audit.view`, `audit.manage` (jumlah `permission::ALL` menjadi 38). `analytics.manage`, `analytics.export`, `audit.view`, dan `audit.manage` bersifat `company_wide`; `analytics.view` tidak, sebab pemegang cabang tetap melihat angka cabangnya. `hr_manager` mendapat tiga izin analytics, `hr_officer` hanya `analytics.view`, dan tidak ada peran yang mendapat `audit.*` | Pemisahan tugas: yang mengurus data HR tidak otomatis mengaudit dirinya sendiri (sama seperti `permissions.manage` dan `employees.sensitive`); tenant yang sudah ada menerimanya lewat migrasi `grant_analytics_and_audit_permissions` |
| Katalog metrik adalah daftar tetap di kode (`analytics/domain/metrics.rs`); `analytics_metric_certifications` menyimpan satu baris per (tenant, metrik) berisi versi yang disertifikasi, pemilik, penyertifikasi, dan catatan validasi | Rumus adalah perilaku produk yang ditinjau dan diuji seperti kode; keputusan angka mana yang resmi milik klien. Menaikkan versi di kode mengembalikan metrik ke draf di semua tenant |
| Metrik berkelas `payroll` dan `legal` tidak tampil sebagai angka dan tidak dapat diekspor sebelum tersertifikasi pada versi yang berlaku; metrik `operational` yang belum tersertifikasi tampil berlabel "Belum tersertifikasi" | Angka yang berbeda diam-diam antara dasbor dan laporan adalah anti-tujuan Task 010 |
| Penyertifikasi bukan pemilik metrik, kecuali ia satu-satunya pemegang `analytics.manage` di tenant dan mengisi catatan validasi; metrik `payroll` dan `legal` selalu butuh catatan validasi | Pemilik dan penyetuju orang berbeda; tenant kecil tetap bisa jalan tanpa melonggarkan aturannya diam-diam |
| `analytics_settings` (satu baris per tenant; tanpa baris berarti nilai bawaan kode): ambang privasi (bawaan 5, 3 sampai 50), masa simpan keluaran laporan (bawaan 7 hari, 1 sampai 30), dan apakah ekspor kelas `confidential` butuh persetujuan (bawaan tidak). Target SLA tidak ada di K1: tabel mendapat kolomnya di fase yang memvalidasinya (K16). K10 menambah tiga kolom nullable lewat `create_access_anomalies`: ambang lonjakan (bawaan 30, 10 sampai 200), cakupan (bawaan 50, 10 sampai 500), dan penolakan (bawaan 3, 2 sampai 20); kosong berarti bawaan kode | Nilai yang belum bisa divalidasi dan diuji tidak disimpan; kebijakan yang belum disetujui klien tidak dikarang |
| Definisi laporan adalah satu baris di `analytics_report_definitions` (id publik acak, pemilik, `visibility`, `archived_at`) dan versi-versinya di `analytics_report_versions` (unik `(definition_id, version)`, tak pernah diubah); keduanya bertenant_id, tanpa kunci asing ke tabel pusat, dan tidak punya kolom jadwal | Run menunjuk versi, bukan definisi, supaya laporan yang dijalankan tahun lalu masih dapat dijelaskan; jadwal ke email luar tidak dibangun (spec §11) |
| Bidang laporan hanya dari allowlist per dataset (`analytics/domain/datasets.rs`) dan klasifikasinya dari `DatasetSpec`; tipe klasifikasi tidak punya `restricted` | Bidang identitas, rekening, dan gaji pokok tidak dapat dipilih lewat jalan mana pun, dan tes memindai semua dataset untuk membuktikannya |
| Run laporan adalah satu baris `analytics_report_runs` (id publik acak, menunjuk definisi dan versi, bertenant_id, tanpa kunci asing ke tabel pusat) yang tidak pernah dihapus; berkas keluarannya ada di vault dan dilepas oleh `analytics:purge-outputs` | Riwayat run mengisi kebutuhan audit bertahun-tahun; yang kedaluwarsa hanya berkasnya (data pribadi), bukan jejaknya |
| Job `analytics:run-report` membawa `tenant_public_id`, `correlation_id`, `requested_by_sub`, id run, dan kunci idempotensi, tidak membawa lingkup; `execute` menurunkan lingkup lagi lewat `derive_audience` dan mengklaim baris run dengan kunci baris | Izin yang dicabut di antara antre dan jalan berlaku; job yang terkirim dua kali menghasilkan satu keluaran |
| Ekspor laporan memakai tabel `export_requests` yang sama dengan ekspor identitas, dibedakan kolom `kind`; kueri `employees` untuk identitas selalu menyaring `kind = 'identity'` dan kueri `analytics` selalu `kind = 'report'`; migrasi `extend_export_requests_for_reports` hanya menambah kolom berbawaan | Satu tabel permintaan ekspor (arahan README) tanpa mengubah perilaku ekspor identitas; tanpa saringan itu, baris laporan akan tampil di halaman identitas dan dapat diputuskan atau diunduh lewat jalur identitas |
| Grant ekspor sekali pakai: diklaim dengan satu `UPDATE` bersyarat dalam transaksi yang sama dengan audit unduhan; grant pengaju yang tidak lagi aktif atau tidak lagi memegang izin ditolak saat unduh | Tidak ada audit berarti tidak ada berkas; unduhan kedua, grant kedaluwarsa, dicabut, dan akun yang disuspend ditolak dan tercatat |
| Kolom `purpose` dan tiga indeks ditambahkan ke `audit_events` oleh `extend_and_index_audit_events` (hanya `ALTER`/`CREATE INDEX`; trigger menolak baris, bukan skema) | Pembaca (K9) dan deteksi anomali (K10) menyaring menurut aksi, aktor, dan `correlation_id`; keperluan akses menjadi kolom, bukan bagian `meta` yang bebas |
| Kategori audit diturunkan saat baca, bukan disimpan (`analytics/domain/taxonomy.rs`); sebuah tes memindai semua aksi di `src/domains/*/domain/events.rs` | Baris audit tidak dapat diisi ulang, jadi kolom kategori tidak berlaku mundur dan menjadi dua kebenaran; menurunkan memberi taksonomi yang sama untuk baris lama dan baru |
| `analytics` menyalin daftar aksi sensitif `employees` sebagai literal, dijaga oleh tes yang membaca sumber `employees` | `analytics` tidak boleh mengimpor enum domain lain; tanpa tes, salinan itu akan melenceng diam-diam |
| Log ekspor (`read_export_log`) hanya membaca: port `Trail` milik `analytics`, dilayani `postgres_audit_reader.rs` yang menyaring tenant pada tiap kueri | §10 spec: baca saja, tanpa audit sendiri dan tanpa event; izin `audit.view` diperiksa use case lewat `Holders` |
| Pembaca jejak (`read_trail`) hanya menampilkan lewat `mask`: kunci `meta` yang diizinkan taksonomi, nomor karyawan (nama hanya dengan `employees.view` dan dalam lingkup), hash terpotong | Baris audit tidak boleh berubah, jadi yang dikendalikan adalah apa yang tampil; aksi tak dikenal menyembunyikan `meta` karena tidak ada yang tahu isinya aman |
| Koreksi adalah baris `audit_corrections` (tabel append-only) ditambah `audit.correction_recorded`; baris audit asli tidak pernah diubah | Bukti tidak ditimpa; pembaca menampilkan koreksi berdampingan |
| Retensi minimum 5 tahun (use case dan `CHECK`), kategori tanpa aturan tidak pernah dapat dibuang, legal hold mengeluarkan baris dari laporan "dapat dibuang" | Aplikasi hanya melaporkan; pelepasan fisik adalah prosedur DBA (K21) karena peran runtime sengaja tidak boleh menghapus |
| `audit_legal_holds` hanya boleh di-`UPDATE` untuk melepas (trigger membandingkan kolom lain), tidak pernah di-`DELETE`; `audit_corrections` append-only penuh | Dua tabel ini bukti; hold yang pernah ada tidak boleh hilang atau diubah alasannya |
| Filter klien hanya mempersempit: hasil = lingkup server ∧ filter laporan ∧ filter klien, dan bidang filter klien tidak boleh lebih sensitif dari kelas laporan; `between` diterapkan oleh run sendiri karena `Condition` milik feed tidak mengenalnya | Pemegang cabang A yang menyaring cabang B mendapat nol baris, dan filter tidak bisa dipakai untuk menebak bidang yang tidak boleh dilihat laporan itu |
| Laporan pada dataset yang menjadi sumber metrik `payroll` ditolak selama metrik itu belum tersertifikasi pada versinya; selebihnya (operasional dan `legal`) dijalankan dan diberi label `uncertified` | Uang tidak keluar sebagai angka sebelum disertifikasi; metrik `legal` (demografi tenaga kerja) berbagi dataset `employees.roster` dengan daftar karyawan, sehingga menolak seluruh dataset akan menutup daftar karyawan biasa. Dasbor (K12) tetap menyembunyikan angka legal yang belum tersertifikasi |
| Tur halaman ada di `shared` (`composables/useTour.ts`, `components/layout/PageTour.vue`); tiap halaman menyebut langkahnya di `guide.tour` dan menandai sasarannya dengan `data-tour` | Satu mesin tur untuk semua domain; `tour.test.ts` gagal bila halaman tanpa tur atau sasarannya tidak ada |
| `approvals` tidak tahu aturan cuti atau lembur: `leave` dan `overtime` mengajukan, membatalkan, dan memutuskan lewat akarnya di dalam transaksinya sendiri, lalu memperbarui barisnya | Workflow tidak mengambil alih aturan domain asal |
| `reimbursement` memakai `approvals` dan `organization` lewat akarnya, dan tidak mengenal `payroll`; `payroll` mengikat klaim ke periodenya lewat `attach_to_cutoff`, `detach_from_cutoff`, `settle_cutoff`, dan `reverse_cutoff` (klaim dibayar kembali disetujui saat periode dibuka lagi) | Satu arah: `payroll` bergantung pada `reimbursement` |
| `cash_advance` memakai `approvals` dan `organization` lewat akarnya, dan tidak mengenal `payroll`: gaji ditanyakan lewat port `Wages` yang dilayani `payroll` dan didaftarkan di `src/app.rs`; `payroll` mengikat cicilan ke periodenya lewat `due`, `attach_to_cutoff`, `fail_in_cutoff`, `detach_from_cutoff`, `deduct_cutoff`, dan `reverse_cutoff` (cicilan dipotong kembali terjadwal, kasbon lunas kembali berjalan) | Satu arah: `payroll` bergantung pada `cash_advance` |
| `statutory` memakai `employees`, `organization`, dan `attendance` (hanya `Zone`, untuk tanggal hari ini) lewat akarnya (profil pajak karyawan: status PTKP, NPWP atau NIK, tanggal masuk dan keluar) dan tidak mengenal `payroll`: yang dibutuhkan dari gaji (upah dasar, bruto bulan itu, akumulasi tahun berjalan) diberikan `payroll` sebagai masukan fungsi `assess`; `payroll` memakai `statutory` lewat akarnya di `payroll/infrastructure/statutory_rules.rs` | Satu arah: `payroll` bergantung pada `statutory` |
| `integrations` tidak mengenal `payroll`: hasil akhir sebuah pengiriman diberi tahu lewat port `Outcomes` milik `integrations`, diimplementasikan `payroll/infrastructure/delivery_outcomes.rs` dan diikat di `src/app.rs`; `payroll` memakai `integrations` lewat akarnya (`enqueue`, `delivery_of`, `cancel`) di `payroll/infrastructure/accounting_deliveries.rs` | Satu arah: `payroll` bergantung pada `integrations` |
| `shared/events` menyebar event ke langganan lewat trait `Fanout` miliknya (`wanted_after`, `fan_out`), diimplementasikan `integrations/infrastructure/registered_fanout.rs` dan diikat di `src/app.rs` | `shared` tidak mengimpor domain; `relay` tetap satu-satunya pembaca outbox |
| `earned_wage` memakai `organization` (orang) dan `integrations` (panggilan keluar bertanda tangan `SignedHttp`) lewat akarnya, dan tidak mengenal `payroll`: upah terakumulasi, cicilan, dan perkiraan BPJS dan PPh 21 ditanyakan lewat port `Accrual` miliknya, diimplementasikan `payroll/infrastructure/figured_accrual.rs` dan diikat di `src/app.rs`; `payroll` memakai `earned_wage` lewat akarnya (`repay_by_payroll`: `due`, `attach`, `fail`, `detach`, `deduct`, `reverse`, `postpone`, `waive`, `unsettled`, `owing`) di `payroll/infrastructure/early_wages.rs` | Satu arah: `payroll` bergantung pada `earned_wage` |
| `reimbursement` memakai `integrations` lewat akarnya (`read_receipt::read`) di `reimbursement/infrastructure/receipt_reader.rs` untuk membaca struk; hasilnya hanya usulan dan tidak pernah mengubah klaim. `integrations` tidak mengenal `reimbursement` | Satu arah: `reimbursement` bergantung pada `integrations` |
| `payroll` hanya membaca `attendance`, `leave`, dan `overtime` lewat akarnya; simulasi dihitung saat halaman dibuka, sedangkan periode yang disusun disimpan sebagai snapshot (`payroll_snapshots`, `payroll_snapshot_lines`) yang dibekukan saat dikunci dan diganti versi baru saat dibuka kembali | Rincian gaji, bukan slip: PPh 21, BPJS, dan THR di luar cakupan |
| `DecisionBar`, `useDecision`, dan `PeoplePicker` pindah ke `shared`; `DecisionBar` menerima `adjustable` (jumlah paling besar yang boleh disetujui) dan `useDecision` mengirim `approved_amount` hanya bila diisi | Dipakai lebih dari satu domain |
| `approvals` menyimpan `adjustable_amount` pada permintaan, yang diisi domain pengaju (reimbursement: jumlah ajuan), tanpa tahu arti jumlahnya; jawaban tetap diputuskan domain pemilik lewat `request-decisions` | Mesin persetujuan tidak bergantung pada reimbursement; yang menentukan sah tidaknya jumlah adalah `reimbursement` |
| `attendance` membaca cuti yang disetujui lewat port `TimeOff` milik `attendance`, diimplementasikan `leave/infrastructure/time_off.rs` dan diikat di `src/app.rs` | `leave` sudah bergantung pada `attendance` |
| `organization` membaca cut-off payroll lewat port `PayCalendar` miliknya, diimplementasikan `payroll/infrastructure/pay_calendar.rs` dan diikat di `src/app.rs` | `payroll` sudah bergantung pada `organization` |
| Log akses data rahasia milik `employees` mengenali nama aksi audit domain lain (`SENSITIVE_ELSEWHERE`), tanpa mengimpornya | Hanya nama yang dibagi; pencatatannya tetap di domain asal |
| Izin baru pada peran bawaan diberikan ke tenant yang sudah ada lewat migrasi tenant | `ensure_tenant` baru berjalan saat ada anggota yang pertama kali masuk, atau saat izin seseorang disimpan |
| `ats` memakai `approvals` dan `organization` lewat akarnya (`Subject::Requisition`; departemen hanya dibaca untuk validasi); `approvals` hanya tahu jenis permintaan dan izin `ats.manage`, tidak aturan rekrutmen | Persetujuan, delegasi, batas waktu, dan Kotak persetujuan tidak diduplikasi; satu arah: `ats` bergantung pada `approvals` |
| `ats` memakai `employees` lewat akarnya di `ats/infrastructure/employee_letters.rs` (port `Letters`: templat surat, penyedia tanda tangan) dan `fill` untuk mengisi isian; `Subject::Offer` mengikuti aturan persetujuan `requisition` (`Subject::ruled_by`); offer disimpan di `ats_offers`, bukan `signature_requests` | Satu pengelola templat dan satu penyedia tanda tangan; kandidat bukan karyawan; satu arah: `ats` bergantung pada `employees` |
| `ats` memberi tahu pewawancara dan pengirim offer lewat port `Team` miliknya (`infrastructure/bell_team.rs`: lonceng `shared/notifications` dan pemegang `ats.evaluate` dari `shared/auth/access.rs`); nama dan status pewawancara dibaca dari `organization` | Domain tidak mengenal tabel lonceng atau peran; use case bisa dijalankan dengan tiruan |
| `ats` memakai `employees` lewat akarnya di `ats/infrastructure/employee_records.rs` (port `Staff`: daftar karyawan untuk cek duplikat, `create_employee`, identitas NIK, dokumen CV, aktivasi, undangan login) dan `payroll` lewat akarnya di `ats/infrastructure/payroll_salaries.rs` (port `Wages`: `run_payroll::record_salary`) | Konversi tidak menulis tabel domain lain: aturan karyawan dan gaji tetap satu tempat. Satu arah: `ats` bergantung pada `employees` dan `payroll`; keduanya tidak mengenal `ats` |
| Status karyawan `incoming` (belum mulai) dipunyai `employees`; `organization::Person.incoming` diisi `employees/infrastructure/org_people.rs`, dan `Person::here()` berarti masih bekerja dan sudah mulai | Calon karyawan hasil konversi belum boleh terhitung atau menyetujui, dan tidak boleh mengajukan apa pun. Satu-satunya pengecualian: perubahan data pribadinya sendiri, termasuk rekening bank (tetap disetujui HR), karena data itu dibutuhkan untuk gaji pertama (diputuskan 2026-12-18). `employees:start` (tiap jam) mengaktifkannya pada tanggal mulai |
| Ganti nama departemen atau posisi diteruskan ke domain yang menyimpan namanya lewat trait `NamedRecords` milik `organization`, didaftarkan sebagai `NameKeepers` di `src/app.rs` (`lms`: aturan penugasan; `performance`: siklus yang belum terbit atau ditutup); sasaran pengumuman diganti oleh `organization` sendiri | `organization` tidak bergantung pada domain lain, dan nama lama tidak boleh tertinggal tanpa anggota |
| K13: webhook tanda tangan diterima `integrations` (inbox, async) dan diproses konsumen `esign` di `employees/infrastructure/esign_consumer.rs`, yang mengimplementasikan `integrations::InboundConsumer` dan didaftarkan di `src/app.rs`; bila tidak ada surat karyawan yang cocok, diteruskan lewat trait `OtherSignatures` (`employees/application/ports.rs`) yang diimplementasikan `ats/infrastructure/offer_signatures.rs`, didaftarkan di `src/app.rs` dan dibaca lewat `employees/infrastructure/registered_signatures.rs` | Satu alamat dan satu pemeriksaan tanda tangan untuk penyedia; `integrations` tidak mengenal `employees` maupun `ats`, `employees` tidak mengenal `ats` |
| Karyawan hasil konversi yang dihapus atau diberhentikan sebelum mulai mengembalikan kursi lowongannya: `employees` memberi tahu lewat trait `NoShows` (`employees/application/ports.rs`) dalam transaksi yang sama, diimplementasikan `ats/infrastructure/seat_returns.rs`, didaftarkan di `src/app.rs` dan dibaca lewat `employees/infrastructure/registered_no_shows.rs` | `employees` tidak mengenal `ats`; catatan karyawan dan kursi tidak boleh berbeda nasib. Yang sudah diaktifkan otomatis tetapi tidak pernah datang ditandai HR lewat kotak centang "Tidak pernah masuk kerja" pada pemutusan atau pengunduran diri (`employment_changes.never_started`); kursi dibuka saat perubahan itu diterapkan |
| Retensi `ats` menghapus berkas lewat port `Vault`, lonceng lewat port `Team`, dan teks persetujuan offer lewat `approvals::run_approvals::redact` | Domain lain tetap satu-satunya penulis tabelnya |
| `performance` membaca orang, garis atasan, dan departemen lewat akar `organization`; lonceng lewat port `Team` dan bukti lewat port `Vault` miliknya; tidak memakai `approvals` | Persetujuan target hanya satu tingkat (atasan) dan melekat pada set target |
| Atasan peserta disimpan di `performance_participants` dan disegarkan saat dibaca atau oleh job pengingat | Pergantian atasan di tengah siklus memindahkan persetujuan tanpa listener lintas domain |
| Jawaban rekan dan bawahan disimpan di `performance_anonymous_responses` tanpa penilai, penugasan, atau waktu; kuncinya UUID acak dan seluruh baris seseorang ditulis ulang tiap kiriman | Manajer dan HR tidak boleh bisa mengetahui penulisnya, juga lewat urutan baris; batasnya terhadap administrator basis data dicatat di rancangan Task 009 |
| Skor penilaian dihitung sesudah penilaian ditutup dan disimpan di `performance_results` saat siklus masuk kalibrasi | Membandingkan skor sebelum dan sesudah satu kiriman akan membuka jawabannya; hasil yang dikalibrasi dan terbit tidak boleh bergerak karena perubahan sesudahnya |
| Skor mentah tidak pernah ditulis ulang; kalibrasi disimpan terpisah beserta riwayat berisi alasan; anggota komite terikat ke data karyawan **dan** akun, hanya departemennya, tidak dirinya | Setiap perbedaan antara skor terhitung dan skor terbit harus bisa dirunut ke orang dan alasannya |
| Domain lain mengambil hasil hanya lewat `performance::approved_results`, yang kosong sebelum siklus terbit; tidak ada tulisan ke `payroll` | Bonus dan promosi memakai hasil yang sudah disetujui, dengan versinya |
| Pertemuan 1-on-1 terikat ke dua data karyawan **dan** dua akun yang tercatat saat dibuat; catatan pribadi dicari menurut akun penulis | HR, atasan berikutnya, dan akun yang ditautkan belakangan tidak boleh membacanya |
| Umpan balik dan 1-on-1 tidak terikat siklus; kelas "penerima dan atasannya" mengikuti garis atasan hari itu, "hanya penerima" terikat ke akun penerima | Siapa yang boleh membaca dinyatakan saat menulis dan ditegakkan di server |
| `lms` membaca orang, departemen, cabang, dan jabatan lewat akar `organization`; lonceng lewat port `Team` dan berkas lewat port `Shelf` miliknya | Sama seperti `performance`: tidak ada akses silang ke isi domain lain |
| Berkas materi di disk privat tanpa sandi (`tenants/{id}/lms/{uuid}`), disajikan `storage::response` | Materi pelatihan bukan data pribadi; video harus bisa dibaca per rentang untuk diputar dan dilompati, yang tidak bisa dilakukan atas berkas tersandi |
| Satu kuis per versi kursus; bank soal se-perusahaan; soal disalin ke `lms_quiz_items` saat versi terbit | Mengubah atau mengarsipkan soal tidak boleh mengubah percobaan yang berjalan atau sudah selesai |
| Kunci jawaban tidak pernah dikirim ke peserta, juga sesudah mengirim; acakan, batas waktu, dan penilaian di server | Jawaban benar yang tampil sesudah percobaan pertama membuat percobaan berikutnya tidak menguji apa pun |
| Sertifikat tidak disimpan sebagai berkas: PDF dibuat saat diunduh dari baris `lms_certificates` yang memuat nama dan judul hari itu | Tidak ada berkas pribadi yang harus dijaga, dan isinya tetap sama |
| Batas unggah 202 MB dan batas waktu 15 menit hanya pada dua rute unggah materi (`LimitUploads`, `Timeout` di `routes/web.rs`) | Rute lain tetap memakai batas bawaan kerangka |
| Versi terbit dibekukan; penugasan terikat pada `version_id`; draf baru menyalin bab dan materi dan berbagi berkas | Peserta tidak kehilangan materi di tengah belajar; berkas dihapus hanya bila tidak dinamai materi mana pun |
| Waktu belajar dihitung server dari selisih denyut per orang (maksimum 45 detik, nol bila lebih dari 90) | Peramban tidak dipercaya menyebut durasi; banyak tab atau kursus tidak menggandakan waktu |

### Keputusan per mutation (§7)

| Mutation | Audit | Event outbox | Idempotency | Transaksi |
|---|---|---|---|---|
| Tambah karyawan | `employee.created` | `hrms.employee.created.v1` | Nomor karyawan unik | Ya |
| Ubah karyawan | `employee.updated` | `updated.v1` / `terminated.v1` | Tanpa perubahan, tanpa tulisan | Ya |
| Ubah profil sendiri | `profile.updated` | `updated.v1` | Tanpa perubahan, tanpa tulisan | Ya |
| Hapus karyawan | `employee.deleted` | `terminated.v1` bila belum berhenti; `updated.v1` (`deleted`) bila belum mulai | Data terhapus tidak ditemukan lagi | Ya |
| Import | `employee.imported`, satu per berkas | Satu per karyawan yang berubah | Nomor karyawan; unggah ulang tidak menulis | Ya |
| Export | `employee.exported`, beserta keperluan dan kolom | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Tautkan / lepas akun | `employee.account_linked` / `_unlinked` | Tidak: hak lihat, bukan perubahan data | Tanpa perubahan, tanpa tulisan | Ya |
| Undang login | `employee.access_invited` per yang terkirim | Tidak | Tidak ada key: mengundang ulang memang mengirim ulang | Baris akses + audit |
| Cabut akses | `employee.access_revocation_requested` | Tidak | Key `revoke:<uuid>` ikut job ke platform | Baris akses + audit |
| Ubah izin | `access.updated` | Tidak | Tanpa perubahan, tanpa tulisan; giliran per orang | Ya |
| Lihat identitas lengkap | `employee.identity_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Ubah identitas | `employee.identity_updated`, nama field saja | `updated.v1`, nama field saja | Tanpa perubahan, tanpa tulisan; giliran per NIK | Ya |
| Ajukan perubahan kerja | `employee.employment_recorded` | Tidak: belum berlaku | Lewat API: `Idempotency-Key`. Di halaman tidak ada key: kiriman ganda terlihat sebagai dua pengajuan | Ya |
| Setujui perubahan kerja | `employee.employment_approved`; juga `organization.line_approved` bila menyebut atasan, `employee.updated` bila langsung berlaku | `employee.movement.v1` (tanggal, prorata); `updated.v1` / `terminated.v1` saat diterapkan | Sekali per pengajuan; giliran per tenant; pengaju dan orang yang bersangkutan ditolak | Ya |
| Tolak perubahan kerja | `employee.employment_rejected` | Tidak | Sekali per pengajuan | Ya |
| Batalkan catatan | `employee.employment_change_cancelled`; juga `organization.line_withdrawn` bila atasan barunya ditarik | Bila sudah disetujui: `employee.movement.v1` dengan `cancelled: true`; `reporting_line_changed.v1` bila garis ditarik | Yang sudah diterapkan atau dibatalkan ditolak; yang membuat lingkaran atasan ditolak utuh; giliran per tenant | Ya |
| Terapkan perubahan jatuh tempo | `employee.updated` tanpa aktor, bila berubah | `updated.v1` / `terminated.v1` bila berubah | `applied_at`: sekali per perubahan yang disetujui | Ya, per perubahan; pencabutan akses dikirim setelahnya |
| Simpan / arsipkan departemen dan jabatan | `organization.department_saved`, `_archived`, `position_saved`, `_archived` | `hrms.organization.changed.v1` | Kode unik; giliran per tenant | Ya |
| Ajukan garis atasan | `organization.line_proposed` | Tidak: belum berlaku | Pengajuan yang sama sedang menunggu ditolak; lewat API juga `Idempotency-Key` | Ya |
| Setujui / tolak garis atasan | `organization.line_approved` / `_rejected` | `hrms.organization.reporting_line_changed.v1` bila disetujui | Sekali per pengajuan; giliran per tenant; siklus ditolak | Ya |
| Akhiri garis matrix | `organization.line_ended` | `reporting_line_changed.v1` | Yang sudah berakhir ditolak | Ya |
| Beri / cabut delegasi | `organization.delegated` / `organization.delegation_revoked` | Tidak | Yang sudah dicabut ditolak | Ya |
| Tandai / batalkan item offboarding | `employee.offboarding_ticked` / `_unticked` | Tidak | Tanpa perubahan, tanpa tulisan; unik per karyawan dan item | Ya |
| Kirim pengingat (termasuk ke atasan langsung untuk akhir kontrak) | Tidak: tidak mengubah data karyawan | Tidak | `reminders_sent` per jenis, subjek, tanggal, dan tahap; sedikitnya sekali | Tidak |
| Daftarkan aset | `employee.asset_registered` | Tidak | Kode dan nomor seri unik; giliran per tenant | Ya |
| Ubah aset inventaris | `employee.asset_updated` | Tidak | Giliran per tenant; status aset yang dipegang tidak berubah di sini | Ya |
| Serahkan aset | `employee.asset_handed_over` | Tidak | Hanya aset tersedia; kode atau nomor seri yang sedang dipegang ditolak | Ya |
| Terima aset kembali | `employee.asset_returned` | Tidak | Yang sudah kembali ditolak | Ya |
| Unggah dokumen | `employee.document_uploaded` | Tidak | Tidak ada key: unggah ulang menyimpan salinan kedua | Baris + audit; berkas ditulis lebih dulu |
| Unduh dokumen | `employee.document_downloaded` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Hapus dokumen | `employee.document_deleted` | Tidak | Yang sudah dihapus tidak ditemukan lagi | Ya |
| Simpan templat dokumen | `signature.template_saved` | Tidak | Nama unik per tenant | Ya |
| Hapus templat dokumen | `signature.template_removed` | Tidak | Yang sudah dihapus tidak ditemukan lagi; dokumen yang sudah dibuat tetap | Ya |
| Buat draf tanda tangan | `signature.requested` | Tidak | Tidak ada key: kiriman ganda terlihat sebagai dua draf | Ya |
| Buang draf | `signature.discarded` | Tidak | Hanya draf | Ya |
| Tandatangani & kirim | `signature.sent` | Tidak; lonceng karyawan | Hanya draf | Ya |
| Karyawan membuka dokumen | Tidak: dicatat di `signature_events` | Tidak | Satu kali per `event_id` | Ya |
| Karyawan menandatangani / menolak (halaman atau webhook) | `signature.signed` / `signature.declined` | Tidak; lonceng HR | `event_id` di `signature_events` sekali; dokumen yang sudah selesai tidak berubah | Ya, termasuk salinan PDF di dokumen karyawan |
| Ajukan export data identitas | `employee.identity_export_requested`, beserta keperluan | Tidak | Tidak ada key: pengajuan ganda terlihat sebagai dua baris | Baris pengajuan + audit |
| Setujui / tolak pengajuan | `employee.identity_export_approved` / `_rejected` | Tidak | Sekali per pengajuan; pengaju tidak bisa memutuskan sendiri | Ya |
| Unduh export data identitas | `employee.identity_exported`, beserta keperluan | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Catat riwayat impor | Tidak: catatan hasil, bukan perubahan data karyawan | Tidak | Satu baris per unggahan, termasuk yang ditolak | Tidak |
| Bandingkan daftar (rekonsiliasi) | `reconciliation.compared`, satu per berkas | Tidak | Unggah ulang memperbarui yang terbuka dan menutup yang sudah tidak ada; giliran per sumber | Ya |
| Tentukan penanggung jawab selisih | `reconciliation.issue_assigned` | Tidak | Hanya yang masih terbuka | Ya |
| Tandai selisih selesai | `reconciliation.issue_resolved` | Tidak | Yang sudah selesai ditolak | Ya |
| Lihat akses data rahasia | Tidak (membaca audit) | Tidak | Tidak perlu | Tidak perlu |
| Tandai notifikasi dibaca | Tidak: hanya milik sendiri | Tidak | Menandai ulang tidak mengubah apa pun | Tidak |
| Simpan / arsipkan lokasi absensi | `attendance.site_saved`, `_archived` | Tidak | Nama unik; giliran per tenant | Ya |
| Tugaskan / akhiri lokasi karyawan | `attendance.site_assigned`, `_unassigned` | Tidak | Giliran per tenant | Ya |
| Simpan / arsipkan shift | `attendance.shift_saved`, `_archived` | Tidak | Kode unik | Ya |
| Susun / salin / hapus roster | `attendance.roster_set`, `_removed` | Tidak | Tumpang tindih dan hari yang sudah diabsen ditolak utuh | Ya |
| Absen masuk / pulang | `attendance.clocked_in`, `_out` | `hrms.attendance.clocked_in.v1`, `clocked_out.v1`; juga `exception.v1` bila perlu ditinjau | `client_key` unik per karyawan; API juga `Idempotency-Key`; giliran per orang | Ya |
| Ajukan / tarik koreksi | `attendance.correction_requested`, `_withdrawn` | Tidak: belum berlaku | Satu koreksi menunggu per shift per tanggal; API juga `Idempotency-Key` | Ya |
| Setujui / tolak koreksi | `attendance.correction_approved`, `_rejected` | `hrms.attendance.correction_approved.v1` bila disetujui; `hrms.attendance.correction_decided.v1` pada setiap keputusan (disetujui atau ditolak; payload: `correction`, `employee_id`, `work_date`, `decision`; tanpa catatan penolakan), di transaksi yang sama; keputusan ulang ditolak sebelum menulis apa pun, jadi tanpa event kedua | Sekali per pengajuan; pengaju ditolak | Ya |
| Tinjau absen | `attendance.punch_approved`, `_rejected` | Tidak | Sekali per absen; pemiliknya ditolak | Ya |
| Impor log mesin (unggah berkas) | `attendance.log_imported`, ditambah `clocked_in`/`_out` per ketukan | Sama seperti absen: `clocked_in.v1`, `clocked_out.v1`, `exception.v1` bila menunggu | Ketukan mesin pada detik yang sama dicatat sekali; ketukan dalam 3 menit diabaikan; satu transaksi dan satu giliran per orang | Ya |
| Kiriman adapter mesin (bertanda tangan) | `attendance.clocked_in`, `_out`, tanpa aktor | Sama seperti impor | Sama seperti impor | Ya |
| Lepas tinjauan ketukan mesin yang sudah berpasangan | `attendance.punch_released` | Tidak | Hanya ketukan mesin yang masih menunggu; loncengnya diselesaikan | Ya |
| Daftarkan / ubah / cabut mesin, minta log ulang | `attendance.machine_added`, `_changed`, `_archived`, `_resend_asked` | Tidak | Nomor seri unik di seluruh platform (basis data pusat `attendance_devices`); tenant ditulis dulu, pusat di transaksi yang sama | Ya |
| Kiriman mesin ADMS (`/iclock`) | `attendance.clocked_in`, `_out`, tanpa aktor | Sama seperti impor | Sama seperti impor; mesin mengulang sampai dijawab `OK` | Ya |
| Simpan / hapus profil pemetaan log mesin | `attendance.log_profile_saved`, `_removed` | Tidak | Nama unik per tenant; nama sama menimpa | Ya |
| Lihat selfie / bukti koreksi | `attendance.selfie_viewed`, `evidence_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Unduh rekap absensi | `attendance.recap_exported` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Ingatkan belum absen | Tidak: tidak mengubah data | Tidak | `alerted_at` per jadwal; lonceng per kunci | Ya |
| Hapus selfie lewat 90 hari | `attendance.selfies_purged`, tanpa aktor | Tidak | Selfie yang sudah dihapus tidak dicari lagi | Tidak: berkas dihapus lebih dulu, yang gagal diulang besok |
| Simpan aturan persetujuan | `approvals.rule_saved` | Tidak | Tiap simpan menaikkan versi; pengajuan yang berjalan tetap pada syaratnya | Ya |
| Ingatkan yang menunggu (`approvals:remind` harian, `approvals:deadlines` tiap jam) | Tidak: tidak mengubah data pengajuan | Tidak | Lonceng per kunci giliran; `reminded_at` sekali per giliran | Tidak perlu |
| Lewat batas waktu (`leave:lapse-approvals`, `overtime:lapse-approvals`) | Setuju otomatis: `approvals.step_approved` / `approved` tanpa aktor, `lapsed: true`. Eskalasi ke HR: tidak | Tidak | `overdue_at` sekali per giliran; giliran yang sudah dijawab ditolak | Ya |
| Tutup pengajuan orang berhenti atau disuspend (`leave:`, `overtime:`, `attendance:`, `profile:close-departed` tiap jam, tanpa aktor) | `leave.cancelled` / `overtime.cancelled` / `attendance.swap_cancelled` / `profile.change_cancelled`, dan `approvals.cancelled` | Tidak | Hanya yang masih menunggu | Ya |
| Simpan batas waktu antrean lain | `approvals.limit_saved` | Tidak | Menulis nilai yang sama | Ya |
| Ingatkan antrean lain (`attendance:`, `employees:`, `organization:chase` tiap jam) | Tidak: tidak mengubah data pengajuan | Tidak | Lonceng per kunci pengingat | Tidak perlu |
| Simpan templat notifikasi | `notifications.template_saved` | Tidak | Menulis nilai yang sama | Ya |
| Ajukan cuti | `leave.requested`, `approvals.submitted`; lonceng penyetuju | `hrms.timeoff.requested.v1` (payload: `request_id`, `employee_id`, `leave_type_id`, `starts_on`, `ends_on`, `days`; tanpa alasan dan lampiran), di transaksi pengajuan; yang ditolak (tumpang tindih, saldo kurang) tidak menerbitkan apa pun | Tanggal yang tumpang tindih ditolak; giliran per orang | Ya |
| Ajukan lembur | `overtime.requested`, `approvals.submitted`; lonceng penyetuju | `hrms.overtime.requested.v1` (payload: `request_id`, `employee_id`, `work_date`, `start_minute`, `end_minute`; tanpa alasan), di transaksi pengajuan | Jam yang tumpang tindih ditolak; giliran per orang | Ya |
| Putuskan cuti / lembur | `approvals.step_approved` / `approved` / `rejected`, dan `leave.*` / `overtime.*` saat selesai | Hanya saat keputusan akhir (bukan tiap tingkat): `hrms.timeoff.approved.v1` / `rejected.v1` dan `hrms.overtime.approved.v1` / `rejected.v1` (payload sama dengan `requested`), di transaksi yang mengubah status; tingkat antara, penolakan karena syarat gugur, dan jawaban ulang tidak menerbitkan apa pun. Keputusan oleh tenggat (`lapse`) juga menerbitkan, tanpa aktor | Tiap tingkat dijawab sekali; giliran per orang | Ya |
| Batalkan cuti / lembur | `leave.cancelled` / `overtime.cancelled`, `approvals.cancelled` bila masih menunggu | `hrms.timeoff.cancelled.v1` / `hrms.overtime.cancelled.v1` (payload sama dengan `requested` ditambah `was`: `pending` atau `approved`); juga saat pengajuan ditutup karena orangnya sudah berhenti (tanpa aktor); pembatalan ulang ditolak tanpa event | Yang sudah dibatalkan ditolak | Ya |
| Simpan / arsipkan jenis cuti | `leave.type_saved`, `_archived` | Tidak | Nama unik | Ya |
| Beri atau kurangi jatah cuti | `leave.granted` | Tidak | Tidak ada key: kiriman ganda menambah dua baris buku besar, dikoreksi dengan angka negatif | Ya |
| Lihat lampiran cuti | `leave.attachment_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Tambah / hapus hari libur, pola hari kerja | `attendance.holiday_added`, `_removed`, `work_week_saved` | Tidak | Satu libur per tanggal | Ya |
| Simpan aturan lembur | `overtime.rules_saved` | Tidak | Menulis nilai yang sama | Ya |
| Simpan / arsipkan kategori reimbursement | `reimbursement.category_saved`, `_archived` | Tidak | Nama unik tanpa membedakan huruf besar kecil; yang diarsipkan tidak ditemukan lagi | Ya |
| Ajukan klaim reimbursement | `reimbursement.requested`, `approvals.submitted`; lonceng penyetuju | Tidak | Struk (sidik SHA-256) atau klaim yang sama dengan klaim aktif ditolak; plafon dihitung dalam satu giliran per karyawan, dengan jumlah yang disetujui bagi klaim yang sudah dijawab dan jumlah ajuan bagi yang menunggu; permintaan persetujuan membawa `adjustable_amount` (jumlah ajuan) sebagai batas atas jawaban | Ya; berkas ditulis lebih dulu dan dibuang bila ditolak |
| Putuskan klaim | `approvals.step_approved` / `approved` / `rejected`, dan `reimbursement.approved` / `rejected` saat selesai (memuat `requested_amount` dan `approved_amount`); `reimbursement.amount_adjusted` (jumlah ajuan, sebelum, sesudah) tiap kali satu giliran mengubah jumlah yang disetujui | Tidak: peristiwa bayar membawa kedua jumlah | Tiap tingkat dijawab sekali; giliran per orang. Penyetuju boleh menyetujui lebih kecil dari ajuan (lebih dari nol, tidak melebihi ajuan) dengan alasan wajib, yang ikut ke catatan giliran dan ke karyawan; tanpa jumlah, klaim dipertahankan seperti sekarang (giliran berikutnya tidak menaikkannya diam-diam); menaikkan kembali dicek ulang terhadap plafon bulan dan tahun tanpa menghitung dua kali klaim itu sendiri; yang ditolak tidak menyimpan jumlah | Ya |
| Batalkan klaim | `reimbursement.cancelled`, `approvals.cancelled` | Tidak | Hanya yang menunggu dan hanya oleh pemiliknya | Ya |
| Tandai klaim dibayar langsung | `reimbursement.paid` | `hrms.reimbursement.paid.v1`: `amount` adalah yang dibayar (`approved_amount`), ditambah `requested_amount` dan `approved_amount`; tambahan field saja, tidak ada konsumen yang rusak, jadi tetap `v1` | Hanya klaim disetujui yang belum ikut periode payroll | Ya |
| Lihat struk klaim | `reimbursement.receipt_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Simpan aturan kasbon | `cash_advance.policy_saved` (termasuk `interest_bps_per_year` dan `max_interest_bps`) | Tidak | Menulis nilai yang sama; satu baris per tenant. Bunga tahunan (basis poin, bawaan 0) tidak boleh melebihi batas bunga, dan batas bunga paling tinggi 10.000 (100%); bawaan batas 2.400 (24%) | Ya |
| Ajukan kasbon | `cash_advance.requested`, `approvals.submitted`; lonceng penyetuju | Tidak | Jumlah ≤ batas kali gaji pokok + tunjangan tetap, tenor ≤ batas, satu kasbon terbuka (batas dapat diatur); dihitung dalam satu giliran per karyawan | Ya |
| Putuskan kasbon | `approvals.step_approved` / `approved` / `rejected`, dan `cash_advance.approved` / `rejected` saat selesai | Tidak | Tiap tingkat dijawab sekali; giliran per orang | Ya |
| Batalkan kasbon | `cash_advance.cancelled`, `approvals.cancelled` | Tidak | Hanya yang menunggu dan hanya oleh pemiliknya | Ya |
| Cairkan kasbon | `cash_advance.disbursed` (dengan `interest_bps` dan `interest_total`); jadwal cicilan dibuat | `hrms.cash_advance.disbursed.v1`: ditambah `interest_bps`, `interest_total`, dan `total` (tambahan field, tetap `v1`) | Hanya kasbon disetujui yang belum cair; bunga flat (pokok x bunga tahunan x tenor / 12, dibulatkan ke rupiah) dikunci saat ini dan tidak ikut berubah bila aturan diubah kemudian; cicilan mulai bulan setelah tanggal cair, cicilan = bagian pokok + bagian bunga, sisa pembagian pokok dan bunga di cicilan terakhir | Ya |
| Lunasi kasbon lebih awal | `cash_advance.settled_early` (`remaining`, `principal`, `interest_due`, `interest_waived`) | `hrms.cash_advance.settled.v1`: `remaining` adalah yang dibayar, ditambah `principal`, `interest_due`, `interest_waived` (tetap `v1`) | Ditolak bila ada cicilan yang sedang dibawa periode payroll; yang dibayar sisa pokok ditambah bunga cicilan yang sudah jatuh tempo (bulan payroll berjalan atau sebelumnya), bunga cicilan mendatang dibebaskan dan dicatat pada tiap cicilan dan di audit | Ya |
| Geser atau bebaskan cicilan gagal | `cash_advance.installment_postponed` / `_waived` | Tidak | Hanya cicilan berstatus gagal; membebaskan wajib beralasan; cicilan yang digeser membawa bagian pokok dan bunga yang sama | Ya |
| Catat gaji | `payroll.salary_recorded`, tanpa angka | Tidak | Tidak ada key: kiriman ganda menambah baris yang sama, yang terakhir berlaku | Ya |
| Simpan cut-off | `payroll.settings_saved` | Tidak | Menulis nilai yang sama | Ya |
| Unduh simulasi payroll | `payroll.exported` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Susun pratinjau periode payroll | `payroll.cutoff_prepared` | Tidak | Satu periode satu kunci penasihat (`pg_advisory_xact_lock`); menyusun ulang menggantikan draf; periode terkunci ditolak | Ya |
| Kunci periode payroll | `payroll.cutoff_locked` | `hrms.payroll.cutoff_locked.v1` | Orang kedua (bukan penyusun) dengan `payroll.lock`; tidak ada penghalang kesiapan; klaim dan cicilan masih layak dibayar, bila tidak `Stale`; draf menjadi final | Ya; gagal sebagian dibatalkan semuanya |
| Serahkan periode ke Finance | `payroll.cutoff_exported` | `hrms.payroll.cutoff_exported.v1` | Kunci idempotensi `<tenant>:<periode>:v<versi>`: serah ulang versi yang sama mengembalikan yang sudah ada; sidik SHA-256 berkas | Ya |
| Unduh berkas serah (CSV/JSON) | `payroll.exported` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Akui periode oleh Finance | `payroll.cutoff_acknowledged`; selisih total: `payroll.export_mismatched` | `hrms.payroll.cutoff_acknowledged.v1`, `hrms.payroll.deduction_reconciled.v1` | Referensi wajib; total harus sama, bila beda dicatat satu pengecualian terbuka dan ditolak; referensi sama diulang tidak berubah, referensi lain ditolak | Ya |
| Selesaikan pengecualian | `payroll.exception_resolved` | Tidak | Geser atau bebaskan cicilan gagal, tutup selisih; membebaskan dan menutup wajib catatan; hanya yang masih terbuka | Ya |
| Buka kembali periode payroll | `payroll.cutoff_reopened`; `reimbursement.payment_reversed`, `cash_advance.deduction_reversed` bila sudah diakui | `hrms.payroll.cutoff_reopened.v1` | `payroll.reopen` dan alasan wajib; snapshot final menjadi digantikan, versi bertambah, kembali ke pratinjau | Ya |
| Simpan titik akuntansi | `integrations.endpoint_saved` (host saja, `active`, `secret_changed`; tidak ada path, tidak ada rahasia) | Tidak | Satu titik per tenant (`tenant_id` unik); rahasia kosong mempertahankan yang tersimpan, rahasia pertama wajib 24 karakter atau lebih; alamat harus https (http hanya untuk localhost di luar produksi, diurai dengan `url`, bukan awalan teks); di produksi alamat jaringan internal ditolak | Ya |
| Uji titik akuntansi | `integrations.endpoint_tested` (diterima atau tidak, kode) | Tidak | Satu panggilan bertanda tangan tanpa percobaan ulang; hasil terakhir disimpan di titik | Ya (hasil), panggilan di luar transaksi |
| Buat pengiriman saat periode diserahkan | Tidak (tercakup `payroll.cutoff_exported`) | Tidak | Satu baris per kunci idempotensi `(tenant_id, idempotency_key)`; hanya bila ada titik aktif; dibuat dalam transaksi serah, jadi serah tidak pernah menunggu penerima; periode yang diserahkan sebelum titik ada tidak dikirim otomatis | Ya, bersama serah |
| Kirim pengiriman jatuh tempo (`integrations:deliver`, tiap menit) | `integrations.delivery_failed` pada kegagalan terakhir | Tidak | Tiap percobaan diklaim dengan compare-and-set pada `attempts` dan masa sewa 5 menit, jadi dua proses tidak mengirim percobaan yang sama; selang 1, 5, 30, 120, 720 menit, paling banyak 6 percobaan; tanpa redirect, batas waktu 10 detik, header `Idempotency-Key` sama di semua percobaan; 2xx berarti diterima penerima, bukan diakui | Ya per hasil; panggilan di luar transaksi |
| Pengiriman gagal (percobaan ke-6) menjadi pengecualian | `payroll.delivery_failed` | Tidak | Satu pengecualian `delivery_failed` terbuka per periode; hanya bila versi periode masih versi yang dikirim; diterima belakangan menutupnya | Ya |
| Kirim ulang pengiriman gagal | `integrations.delivery_resent` | Tidak | Hanya status gagal (selain itu ditolak); isi dan kunci tidak berubah; percobaan dihitung dari awal | Ya |
| Buat atau ubah langganan webhook (`integrations.manage` company-wide) | `integrations.subscription_saved` (id, host, pola, kelas yang tercakup, jenis referensi, aktif, baru atau tidak; tanpa rahasia, tanpa jalur alamat) | Tidak | Alamat diperiksa `check_url` seperti akuntansi; pola harus sah; `*` butuh persetujuan; rahasia hanya saat dibuat (`sealed` 24..200 karakter, atau `env:HRMS_INTEGRATION_*` yang ada dan cukup panjang); paling banyak 20 per tenant | Ya |
| Aktifkan atau nonaktifkan langganan | `integrations.subscription_activated` / `integrations.subscription_deactivated` (id) | Tidak | Keadaan yang sama tidak menulis apa pun; diaktifkan lagi hanya menerima event sesudahnya; pengiriman tertunda ditahan selama nonaktif | Ya |
| Putar rahasia langganan | `integrations.subscription_secret_rotated` (id, jenis referensi lama dan baru; tanpa nilai) | Tidak | Referensi baru diperiksa seperti saat dibuat; yang lama menandatangani `x-hrms-signature-previous` selama 24 jam | Ya |
| Sebar event ke langganan (`relay`, sistem) | Tidak | Tidak (memakai event yang sudah ada) | Satu transaksi per event: baris pengiriman dan `fanned_out_at`; unik `(subscription_id, event_id)` | Ya |
| Kirim webhook jatuh tempo (`integrations:deliver-webhooks`, tiap menit) | `integrations.webhook_failed` pada kegagalan terakhir | Tidak | Klaim compare-and-set pada `attempts` dengan sewa 5 menit; `Idempotency-Key = event_id`; `check_url` diulang dan `SignedHttp` tanpa redirect, 10 detik, DNS publik di produksi; status dan latensi dicatat tiap percobaan; kegagalan beruntun per langganan | Ya per hasil; panggilan di luar transaksi |
| Kirim ulang webhook gagal (`integrations.manage`) | `integrations.webhook_resent` (id pengiriman, id langganan, `event_id`) | Tidak | Hanya status `failed` pada langganan aktif; badan dan `event_id` tidak berubah; percobaan dihitung dari awal; dua kali berturut-turut = satu pengiriman | Ya |
| Terima webhook masuk (penyedia, bertanda tangan) | Tidak: efeknya diaudit konsumen | Tidak | Ditolak tanpa baris bila tanda tangan, cap waktu, penyedia, event, atau organisasi salah; satu baris per `(tenant, konsumen, event_id)`; kiriman ulang `200 duplicate` | Ya, satu baris; antrean di luar transaksi |
| Proses inbox (`ProcessInboxJob` dan `integrations:process-inbox`, sistem) | Efek: sama dengan baris konsumennya; `integrations.inbox_dead` pada kegagalan terakhir (percobaan, konsumen, `event_id`; tanpa isi) | Sesuai konsumen | Klaim compare-and-set pada `status` dan `attempts`, sewa 5 menit; hasil hanya ditulis pemegang klaim; konsumen `esign` dedup lagi lewat `signature_events` dan keadaan surat; jeda 1, 5, 30, 120 menit, lalu `dead` | Ya per hasil; `dead` bersama auditnya; konsumen membawa transaksinya sendiri |
| Kirim ulang dari DLQ (`integrations.manage`) | Webhook `integrations.webhook_resent`, akuntansi `integrations.delivery_resent`; outbox, inbox, dan notifikasi `integrations.dead_letter_resent` (sumber, nomor, event, referensi) | Tidak | Hanya yang berstatus gagal (compare-and-set); isi dan `event_id` tidak berubah; percobaan dihitung dari awal; dua kali berturut-turut = satu pengiriman; massal: satu sumber, paling banyak 100, tiap butir transaksinya sendiri | Ya per butir, bersama auditnya |
| Buang dari DLQ (`integrations.manage`) | `integrations.dead_letter_discarded` (sumber, nomor, event, referensi; alasannya di `dead_letter_actions`, tidak di audit) | Tidak | Alasan wajib; hanya yang berstatus gagal; baris ditandai `discarded` (outbox: cukup catatannya, barisnya dikunci selama dicatat), tidak pernah dihapus; satu catatan per `(tenant, sumber, nomor)`; yang dibuang tidak dikirim ulang oleh `outbox:retry`, relay, penjadwal mana pun, atau kirim ulang semua notifikasi | Ya, tanda, catatan, dan audit |
| Jalankan rekonsiliasi event (`integrations.manage`): internal atau dengan daftar ID penerima | `integrations.reconciliation_run` (jenis, langganan, hitungan; tanpa daftar ID dan tanpa nama berkas) | Tidak | Jendela harus sah dan memuat paling banyak 50.000 event; daftar paling banyak 50.000 baris, tiap ID UUID, selain itu seluruh unggahan ditolak dengan laporan per baris; internal membuat pengiriman yatim lewat unik `(subscription_id, event_id)` sehingga mengulang tidak menggandakan | Ya, pengiriman yatim, run, dan audit |
| Kirim ulang yang kurang di penerima (`integrations.manage`) | `integrations.reconciliation_redelivered` (nomor run, langganan, hitungan dibuat, dihidupkan, menunggu, dilewati) | Tidak | Hanya run daftar, langganan aktif, dan sekali per run (compare-and-set pada `redelivered_at`); `event_id` dan badan tidak berubah; satu pengiriman per langganan; yang dibuang orang tidak dihidupkan | Ya |
| Pengakuan lewat API (`POST /api/v1/hrms/payroll/exports/{key}/acknowledgement`) | `payroll.cutoff_acknowledged`; selisih total: `payroll.export_mismatched` | `hrms.payroll.cutoff_acknowledged.v1`, `hrms.payroll.deduction_reconciled.v1` | Use case yang sama dengan halaman; `payroll.manage`; kunci yang tidak ada di tenant pemanggil `404` siapa pun pemiliknya; versi tergantikan `409 export_superseded`; total beda `409 export_mismatch` dan periode tetap diserahkan; referensi sama diulang `replayed: true` tanpa tulisan | Ya |
| Buka kembali periode: batalkan pengiriman | `payroll.cutoff_reopened` memuat `delivery_called_off` | Tidak | Pengiriman versi lama yang belum diterima dibatalkan; pengecualian `delivery_failed` ditutup | Ya, bersama pembukaan |
| Unduh selisih akuntansi (CSV) | Tidak (hanya baca) | Tidak | Sel teks yang berawal `=`, `+`, `-`, atau `@` diberi awalan `'`; angka tetap angka | Tidak perlu |
| Buka rincian gaji sendiri | `payroll.payslip_viewed`, satu baris `payroll_slip_views` | Tidak | Hanya periode yang sudah diserahkan dan hanya milik sendiri (yang lain 404) | Tidak perlu |
| Tambah tarif atau tabel tarif | `statutory.rates_added` (jenis, kode, tanggal berlaku, jumlah baris; tanpa angka) | Tidak | Perlu `statutory.manage`; sumber wajib; tarif yang sama (jenis, kode, tanggal) ditolak; tabel harus urut, baris terakhir tanpa batas; tarif tidak pernah ditimpa, periode terkunci tidak berubah | Ya |
| Muat tarif bawaan | `statutory.defaults_loaded` | Tidak | Hanya bila belum ada tarif; tiap baris membawa sumbernya | Ya |
| Simpan pengaturan perhitungan | `statutory.settings_saved` (menyala atau tidak, kelas risiko) | Tidak | Kelas risiko 1 sampai 5; menulis nilai yang sama; hanya memengaruhi pratinjau yang disusun sesudahnya | Ya |
| Simpan data pajak karyawan | `statutory.employee_saved` (jenis perubahan, tanpa status dan alasan); status PTKP juga menjadi perubahan identitas di audit `employees` | Tidak | Status hanya salah satu dari delapan (K/I dan HB ditolak dengan alasan PP 58/2023 Pasal 2 ayat 4); audit juga memuat `gross_up`, `foreign_national`, `residency`, `domestic_from`, `domestic_until`; gross-up hanya bersama `tax_borne`; tanggal berakhir tidak sebelum tanggal mulai dan sama tahun; iuran yang tidak dikenakan wajib beralasan, satu per jenis; menyimpan ulang mengganti isi sebelumnya | Ya |
| Tambah atau hapus hari raya THR | `statutory.thr_added`, `statutory.thr_removed` | Tidak | Periode berbentuk `YYYY-MM`; hari raya menghasilkan baris `Thr` di pratinjau periodenya | Ya |
| Susun pratinjau dengan perhitungan menyala | `payroll.cutoff_prepared` (versi aturan `hrms.payroll.rules.v2`) | Kontrak ekspor `hrms.payroll.cutoff.v2` | Baris `Bpjs`, `Pph21`, `Thr`, `EmployerContribution`, `TaxBorne`; baris tarif yang dipakai disimpan di `basis`; bersih negatif, status PTKP kosong, atau tarif tidak ada menjadi penghalang kunci. Hanya bila ada baris `tax_allowance` (gross-up), `pph21_surcharge` (tambahan 20% tanpa NPWP/NIK), `pph26`, atau `loan_benefit` (manfaat pinjaman bunga rendah), versi aturan `hrms.payroll.rules.v4` dan kontrak `hrms.payroll.cutoff.v4` (v3 ditambah empat komponen itu); periode yang tidak memuatnya tetap v2 atau v3 | Ya |
| Simpan aturan penarikan upah | `earned_wage.policy_saved` (penyedia, host alamat, batas, biaya, versi syarat, pernyataan dan versinya; tanpa rahasia dan tanpa jalur alamat) | Tidak | `earned_wage.manage` company-wide; mati bawaan, menyalakan butuh pernyataan; batas 1-100%, minimum tidak melebihi maksimum, biaya tetap paling banyak Rp 1.000.000 atau persen paling banyak 1000 basis poin; alamat https (http hanya loopback di luar produksi), jaringan internal ditolak di produksi; rahasia pertama wajib 24 karakter atau lebih, rahasia kosong mempertahankan yang tersimpan; versi syarat naik bila batas persen, minimum, maksimum, jumlah per periode, masa kerja minimal, biaya, atau teks syarat berubah (penyimpanan pertama sebelum pernah dinyalakan tidak menaikkan) | Ya |
| Setujui syarat penarikan | `earned_wage.consent_given` (versi syarat) | Tidak | Satu persetujuan per (karyawan, versi); versi yang bukan versi sekarang ditolak; menyetujui ulang tidak menambah baris | Ya |
| Tarik upah | `earned_wage.requested`, lalu `earned_wage.paid`, `.failed`, atau `.unknown` | `hrms.earned_wage.paid.v1` saat dibayarkan | Kunci formulir `(tenant_id, client_key)` unik: kiriman ganda mengembalikan penarikan yang sama; kunci per karyawan `pg_advisory_xact_lock` menyerialkan permintaan; persetujuan versi sekarang, batas (`limit`) dan jumlah per periode diperiksa di dalam kunci; yang melebihi batas ditolak sebelum dikirim; referensi penarikan menjadi `Idempotency-Key` ke penyedia; baris `requested` dibuat dan diklaim (compare-and-set pada `attempts`) di transaksi sendiri, panggilan ke penyedia di luar transaksi | Ya per langkah; panggilan di luar transaksi. Lewat rute bearer `POST /api/v1/hrms/earned-wage/withdrawals`, kunci klien diturunkan dari `Idempotency-Key` (wajib); lonceng lewat port `Bell` (`earned_wage/infrastructure/bell_notices.rs` memakai `shared::notifications`), hanya saat status benar-benar berpindah, satu per penarikan dan keadaan |
| Tanya status penarikan (`earned_wage:reconcile` tiap lima menit, atau tombol) | `earned_wage.status_checked`, bila berubah `earned_wage.paid` atau `.failed` | `hrms.earned_wage.paid.v1` bila dibayarkan | `unknown` ditanyakan ke penyedia sebelum apa pun dikirim lagi; penyedia menjawab "tidak ada" (404) maka referensi yang sama dikirim ulang paling banyak 3 kali; penarikan yang tidak pernah terkirim dikirim sekali; satu tenant yang gagal tidak menghentikan yang lain | Ya per hasil; panggilan di luar transaksi |
| Catat hasil atau tutup penarikan | `earned_wage.confirmed` (dibayarkan atau tidak, catatan), `earned_wage.closed` | Tidak | `earned_wage.manage`; catatan wajib; hanya `unknown` bisa dicatat hasilnya dan hanya `failed` bisa ditutup; yang sudah ditutup tidak berubah | Ya |
| Potong penarikan di payroll (kunci periode) | Tidak ada baris audit EWA sendiri: `payroll.cutoff_locked` mencatat kuncinya; snapshot memuat baris `ewa` negatif; potongan yang kurang membuat pengecualian periode `ewa_deduction_failed` | Tidak | Dari `room` K1 yang sama dengan kasbon, sesudah BPJS dan PPh 21; ikatan ke snapshot dengan compare-and-set dan hitungan baris (409 bila `Stale`); penarikan `unknown` tidak diikat dan menjadi peringatan kesiapan; kontrak ekspor `hrms.payroll.cutoff.v3` hanya bila ada baris `ewa` | Ya, bersama kunci |
| Akui periode: potongan penarikan | `earned_wage.repaid` | `hrms.earned_wage.repaid.v1` | Hanya yang terikat di snapshot yang diakui; diulang tidak berubah | Ya, bersama pengakuan |
| Buka kembali periode: lepas penarikan | `earned_wage.repayment_reversed` bila sudah diakui; ikatan dilepas; pengecualian `ewa_deduction_failed` terbuka ditutup | Tidak | Snapshot lama tidak berubah; yang digeser atau dibebaskan tetap | Ya, bersama pembukaan |
| Geser atau bebaskan potongan penarikan yang gagal | `earned_wage.repayment_postponed` / `_waived` | Tidak | Hanya pengecualian `ewa_deduction_failed` terbuka; geser ke periode berikutnya, jumlah tetap; membebaskan wajib catatan | Ya |
| Unduh eksposur penarikan (CSV) | `earned_wage.exposure_exported` (jumlah baris) | Tidak | `earned_wage.manage` company-wide; sel teks lewat `safe_cell`; hasilnya kalimat tetap tanpa alamat atau isi balasan penyedia | Tidak perlu |
| Simpan pembaca struk | `integrations.reader_saved` (penyedia, host, menyala atau tidak, pernyataan dan versinya, `secret_changed`; tanpa rahasia dan tanpa jalur) | Tidak | `integrations.manage` company-wide; mati bawaan, menyalakan butuh pernyataan (`hrms.receipt.reader.declaration.v1`); alamat https (http hanya loopback di luar produksi), jaringan internal ditolak di produksi; rahasia pertama 24 karakter atau lebih | Ya |
| Baca struk untuk formulir klaim | `integrations.receipt_sent` (penyedia, host, SHA-256, byte; tanpa isi) ditulis **sebelum** dikirim; `reimbursement.receipt_read` (penyedia dan apakah ada total, tanpa isi) saat hasil disimpan | Tidak | Hanya bila pembaca menyala; batas berkas 5 MB, pdf, jpg, png; hasil disimpan per (tenant, karyawan, SHA-256) dan menggantikan hasil sebelumnya; pembaca yang gagal atau mati tidak menulis apa pun selain catatan kirim dan tidak menghalangi klaim; panggilan di luar transaksi | Ya (hasil) |
| Ajukan klaim dengan hasil baca | `reimbursement.requested` seperti biasa; hasil baca ditautkan ke klaim berdasar SHA-256 berkas yang diunggah | Tidak | Hasil dicari untuk (karyawan, berkas) dan tidak pernah dari isian formulir; cek "Total struk dan klaim" berstatus peringatan bila selisih lebih dari 1% dari jumlah klaim | Ya, bersama klaim |
| Unduh data bukti potong tahunan (CSV) | `payroll.withholding_exported` (tahun, jumlah baris) | Tidak | Perlu `statutory.manage` company-wide; hanya karyawan yang periode terakhirnya terkunci; sel teks lewat `safe_cell`; ditandai bukan dokumen DJP | Tidak perlu |
| Unduh data untuk templat BPA1 (CSV, `/payroll/withholding/bpa1`) | `payroll.withholding_exported` (tahun, jumlah baris), sama dengan berkas angka setahun | Tidak | Izin dan syarat sama; kolom berurutan seperti lembar DATA templat DJP 7 November 2024, ditambah empat kolom pembantu yang bukan milik templat; yang tidak diketahui HRMS dikosongkan dan disebut di kolom terakhir; rincian penghasilan dijumlahkan dari baris snapshot dan dibandingkan dengan bruto yang dipakai menghitung pajak; yang kena PPh Pasal 26 tidak ada; sel lewat `safe_cell`; ditandai bukan dokumen DJP | Tidak perlu |
| Kirim periode yang belum pernah dikirim ke sistem akuntansi (`POST /payroll/reconciliation/deliveries`) | `payroll.deliveries_queued` (daftar periode) bila ada yang masuk antrean | `hrms.payroll.cutoff_exported.v1` dengan isi dan kunci yang sama dengan serah asli | `payroll.manage`; tidak pernah otomatis saat titik akuntansi disimpan; hanya periode berstatus diserahkan (belum diakui) versi sekarang yang tidak punya pengiriman; titik akuntansi tidak ada atau mati menolak dengan alasannya dan tidak mengirim; kunci idempoten yang sama membuat pengiriman paling banyak satu walau tombol ditekan berulang atau serentak (periode dikunci per periode di transaksi) | Ya |
| Ajukan / batalkan perubahan data pribadi | `profile.change_requested`, `_cancelled` | Tidak: belum berlaku | Satu pengajuan menunggu per orang; API juga `Idempotency-Key`; giliran per tenant | Ya |
| Setujui / tolak perubahan data pribadi | `profile.change_approved` / `_rejected`; bila disetujui juga audit perubahan karyawan atau identitas | `updated.v1` bila disetujui | Sekali per pengajuan; pemohon sendiri ditolak | Ya |
| Buka pengajuan perubahan data atau buktinya | `employee.identity_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Ubah zona waktu tenant | `organization.time_zone_changed` (lama, baru, jumlah periode terkunci) | `hrms.organization.time_zone_changed.v1` | Giliran per tenant; zona yang sama tidak menulis; bila ada periode payroll terkunci atau diserahkan yang belum diakui, butuh pernyataan `knows`; data lama tidak berubah | Ya |
| Simpan / tarik pengumuman | `organization.announcement_saved`, `_withdrawn` | Tidak | Giliran per tenant; menarik ulang tidak menulis | Ya |
| Terbitkan pengumuman (halaman atau `announcements:publish-due` tiap menit, tanpa aktor) | `organization.announcement_published` | `hrms.organization.announcement_published.v1` | Hanya draf yang jatuh tempo; lonceng per kunci pengumuman; giliran per tenant | Ya |
| Baca pengumuman, pilih polling | Tidak: hanya jawaban sendiri | Tidak | Satu baca per versi; satu suara per orang, pilihan baru menggantikan | Satu tulisan |
| Unduh lampiran pengumuman | Tidak (hanya baca) | Tidak | Tidak perlu | Tidak perlu |
| Simpan pengaturan email perusahaan | `notifications.settings_changed` | Tidak | Menulis nilai yang sama | Ya |
| Nyalakan / matikan email sendiri | Tidak: hanya milik sendiri | Tidak | Menulis nilai yang sama; API juga `Idempotency-Key` | Satu tulisan |
| Kirim email notifikasi (`notifications:email` tiap menit) | Tidak: status di `notification_deliveries` | Tidak | Unik per notifikasi dan saluran; kunci per tenant; sedikitnya sekali | Tidak: kirim lalu catat |
| Kirim ulang email gagal | Tidak: hanya mengantrekan lagi | Tidak | Hanya yang berstatus gagal | Satu tulisan |
| Buat draf permintaan tenaga kerja | `ats.requisition_created` | `hrms.ats.requisition_created.v1` | Kunci formulir unik per (tenant, pengaju): kiriman ganda mengembalikan draf yang sama; nomor `REQ-<tahun>-<urut>` diberikan di bawah kunci penasihat per tenant dan tahun | Ya |
| Ubah draf permintaan | `ats.requisition_updated` (nama field saja) | Tidak: belum diajukan | Tanpa perubahan, tanpa tulisan; hanya draf milik sendiri | Ya |
| Ajukan permintaan tenaga kerja | `ats.requisition_submitted`, `approvals.submitted`; lonceng penyetuju | `hrms.ats.requisition_submitted.v1` | Yang sudah menunggu tidak ditulis ulang; satu permintaan persetujuan per permintaan (unik) | Ya |
| Putuskan permintaan tenaga kerja | `approvals.step_approved` / `approved` / `rejected`, dan `ats.requisition_approved` / `rejected` saat selesai | `hrms.ats.requisition_approved.v1` / `rejected.v1` | Tiap tingkat dijawab sekali; pengaju tidak memutuskan miliknya | Ya |
| Buka, tahan, lanjutkan, tutup permintaan | `ats.requisition_opened` / `_held` / `_resumed` / `_closed` (alasan) | `hrms.ats.requisition_opened.v1` dan seterusnya | Yang sudah berstatus itu tidak ditulis ulang; perpindahan lain yang tidak sah ditolak | Ya |
| Batalkan permintaan | `ats.requisition_cancelled`, `approvals.cancelled` bila menunggu | `hrms.ats.requisition_cancelled.v1` | Hanya pengaju, hanya draf atau menunggu; yang sudah dibatalkan tidak ditulis ulang | Ya |
| Kurangi jumlah yang disetujui | `ats.requisition_headcount_changed` (sebelum, sesudah) | `hrms.ats.requisition_headcount_changed.v1`; `filled.v1` bila jadi terpenuhi | Jumlah sama tidak ditulis; tidak boleh di bawah yang sudah dipekerjakan atau di atas yang disetujui | Ya |
| Catat satu penerimaan (dipakai konversi, Fase A4) | `ats.requisition_hire_recorded`; `ats.requisition_filled` bila penuh | `hrms.ats.requisition_filled.v1` bila penuh | Ditolak bila sudah penuh; giliran per permintaan | Ya |
| Kursi dikembalikan: karyawan hasil konversi dihapus atau diberhentikan sebelum mulai, atau diakhiri dengan penanda HR "Tidak pernah masuk kerja" meski sudah diaktifkan. Lowongan terpenuhi kembali ke status sebelumnya; yang ditutup atau dibatalkan hanya berkurang jumlahnya | `ats.requisition_seat_returned` (jumlah, konversi, status) | Tidak ada | Sekali per konversi (`seat_returned_at`); giliran per permintaan | Ya |
| Tambah kandidat beserta persetujuannya | `ats.candidate_created` (id persetujuan) | `hrms.ats.candidate_created.v1` (hanya id) | Kunci formulir unik per (tenant, pengirim); giliran kandidat per tenant sehingga cek duplikat tidak berpacu | Ya |
| Ubah data kandidat | `ats.candidate_updated` (nama field saja) | `hrms.ats.candidate_updated.v1` | Tanpa perubahan, tanpa tulisan; duplikat baru ditolak kecuali ditegaskan | Ya |
| Unggah atau ganti CV | `ats.candidate_cv_uploaded` | `hrms.ats.candidate_cv_uploaded.v1` | Isi yang sama (sha256) tidak ditulis ulang; berkas lama dihapus setelah transaksi | Ya |
| Catat persetujuan baru | `ats.candidate_consent_recorded` (id persetujuan) | `hrms.ats.candidate_consent_recorded.v1` | Cara, tanggal, versi teks, dan bukti yang sama tidak ditulis ulang | Ya |
| Talent pool | `ats.candidate_talent_pool_changed` | `hrms.ats.candidate_talent_pool_changed.v1` | Nilai yang sama tidak ditulis | Ya |
| Gabungkan dua catatan kandidat | `ats.candidates_merged` (id yang dilebur) | `hrms.ats.candidates_merged.v1` | Yang sudah dilebur ke sana tidak ditulis ulang; hanya pasangan yang tampak orang sama. Lamaran, riwayat, wawancara, dan skor ikut pindah dalam transaksi yang sama (`combined_requisition_ids` di meta bila disatukan) | Ya |
| Impor kandidat | Satu `ats.candidates_imported` (hitungan dan id) | `hrms.ats.candidate_created.v1` per kandidat | Duplikat dilewati, jadi mengimpor ulang tidak menambah; satu galat membatalkan semua | Ya |
| Buka rincian kandidat, unduh CV atau bukti | `ats.candidate_viewed`, `ats.candidate_cv_downloaded`, `ats.candidate_consent_evidence_viewed` | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Masukkan kandidat ke lowongan (juga lamar lagi) | `ats.application_added` (kandidat, permintaan, tahap) | `hrms.ats.application_added.v1` (hanya id) | Satu lamaran per (tenant, kandidat, permintaan); yang masih berjalan tidak ditulis ulang; giliran kandidat per tenant lalu permintaan | Ya |
| Pindahkan lamaran antar tahap | `ats.application_moved` (dari, ke, status; alasan hanya di riwayat terenkripsi) | `hrms.ats.application_moved.v1` | Versi lamaran: kartu yang sudah dipindahkan orang lain ditolak; tujuan yang sama dari orang yang sama tidak ditulis ulang | Ya |
| Catat kandidat mundur | `ats.application_withdrawn` | `hrms.ats.application_withdrawn.v1` | Yang sudah mundur tidak ditulis ulang; versi lamaran | Ya |
| Tambah, ganti nama, urutkan, hapus tahap | `ats.stage_added` / `_renamed` / `_reordered` / `_removed` | `hrms.ats.stages_changed.v1` | Nama unik per permintaan; nilai yang sama tidak ditulis; yang berisi kandidat ditolak | Ya |
| Jadwalkan wawancara | `ats.interview_scheduled` (id pewawancara); lonceng pewawancara | `hrms.ats.interview_scheduled.v1` | Kunci formulir unik per (tenant, pengirim) | Ya |
| Batalkan wawancara | `ats.interview_cancelled`; lonceng pewawancara | `hrms.ats.interview_cancelled.v1` | Yang sudah dibatalkan tidak ditulis ulang; yang sudah punya scorecard ditolak | Ya |
| Serahkan scorecard | `ats.scorecard_submitted` (id saja, tanpa skor) | `hrms.ats.scorecard_submitted.v1` | Satu per (tenant, wawancara, pewawancara); kiriman sama tidak ditulis ulang; isi berbeda ditolak | Ya |
| Buat offer (juga versi baru) | `ats.offer_created` (id offer, lamaran, permintaan, versi, status) | `hrms.ats.offer_created.v1` (sama, tanpa nama dan gaji) | Kunci formulir unik per (tenant, pembuat); paling banyak satu offer berlaku per lamaran (indeks unik parsial) | Ya |
| Ubah draf offer yang belum pernah diajukan | `ats.offer_updated` | `hrms.ats.offer_updated.v1` | Isi yang sama tidak ditulis; selain draf seperti itu, mengubah berarti tarik lalu versi baru dalam satu transaksi | Ya |
| Ajukan persetujuan offer di atas anggaran | `ats.offer_submitted`, `approvals.submitted`; lonceng penyetuju | `hrms.ats.offer_submitted.v1` | Yang sudah menunggu tidak ditulis ulang; satu permintaan persetujuan per versi | Ya |
| Putuskan offer | `approvals.step_approved` / `approved` / `rejected`, dan `ats.offer_approved` / `rejected` saat selesai | `hrms.ats.offer_approved.v1` / `rejected.v1` | Tiap tingkat dijawab sekali; pengaju tidak memutuskan miliknya | Ya |
| Kirim offer | `ats.offer_sent` | `hrms.ats.offer_sent.v1` | Yang sudah terkirim tidak ditulis ulang; penyedia dipanggil sekali di bawah kunci kandidat dan permintaan | Ya |
| Catat jawaban offer | `ats.offer_accepted` / `_declined` / `_no_response` (alasan hanya terenkripsi di baris offer) | `hrms.ats.offer_accepted.v1` dan seterusnya | Jawaban yang sama tidak ditulis ulang; jawaban lain ditolak | Ya |
| Tarik offer (juga karena lamaran berakhir atau digabung) | `ats.offer_withdrawn`, `approvals.cancelled` bila menunggu | `hrms.ats.offer_withdrawn.v1` | Yang sudah ditarik tidak ditulis ulang | Ya |
| Offer kedaluwarsa (`ats:offers-due`) | `ats.offer_expired` tanpa aktor | `hrms.ats.offer_expired.v1` | Hanya yang masih `sent`; diperiksa ulang di bawah kunci | Ya |
| Ingatkan offer yang hampir berakhir (`ats:offers-due`) | Tidak: offer tidak berubah, hanya tanda sudah diingatkan | Tidak | `reminded_on` diisi sekali per versi; lonceng dengan kunci per offer | Ya |
| Unduh surat penawaran | `ats.offer_downloaded` dengan subjek `ats_candidate:{id}` (masuk Akses data rahasia) | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Konversi kandidat menjadi karyawan | `ats.candidate_converted` (id, cara, tanggal mulai, nama bidang) dan audit `employees`/`payroll` dari antarmukanya | `hrms.ats.candidate_converted.v1` (id saja) | Satu konversi per lamaran (indeks unik); kiriman ulang mengembalikan yang pertama; satu transaksi di bawah kunci kandidat dan permintaan | Ya |
| Karyawan "Belum mulai" menjadi aktif (`employees:start`, **Aktifkan sekarang**) | `employee.updated` dengan atau tanpa aktor, dan `employee_history` "Mulai bekerja". Perjanjian pertama yang masih menunggu dimajukan ke hari itu | Event karyawan diubah | Hanya yang masih `incoming`; diperiksa ulang di bawah kunci struktur | Ya |
| Undang masuk dari onboarding | Audit undangan `employees` | Milik `employees` | Layanan akses `employees` yang menentukan siapa yang perlu diundang | Milik `employees` |
| Simpan / hapus templat onboarding | `ats.onboarding_template_saved` / `_removed` (id, departemen, jumlah tugas) | Tidak (konfigurasi) | Satu templat per departemen dan satu umum (indeks unik) | Ya |
| Beri penanggung jawab tugas | `ats.onboarding_task_assigned` (dari, ke); lonceng pemilik baru | Tidak | Pemilik yang sama tidak ditulis ulang | Ya |
| Selesaikan tugas onboarding | `ats.onboarding_task_completed` | `hrms.ats.onboarding_task_completed.v1` | Yang sudah selesai tidak ditulis ulang | Ya |
| Unduh bukti tugas | `ats.onboarding_evidence_viewed` bersubjek `employee:{id}` (masuk Akses data rahasia) | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Ingatkan / eskalasi tugas (`ats:onboarding-due`) | `ats.onboarding_task_escalated` tanpa aktor saat terlambat; pengingat hanya menandai | Tidak | `reminded_on` / `escalated_on` sekali per tugas; lonceng berkunci per tugas | Ya |
| Ubah jadwal wawancara | `ats.interview_rescheduled`; lonceng pewawancara diganti | `hrms.ats.interview_rescheduled.v1` | Jadwal yang sama tidak ditulis ulang | Ya |
| Ingatkan scorecard (`ats:scorecards-due`) | Tidak: hanya menandai sudah diingatkan | Tidak | `reminded_on` sekali per pewawancara; lonceng berkunci | Ya |
| Unggah atau hapus CV tanpa kontak | `ats.candidate_shared_cv_uploaded` / `_removed` | Tidak: salinan untuk pewawancara, tanpa konsumen | Isi yang sama tidak ditulis ulang | Ya |
| Jawaban offer dari penyedia tanda tangan | Sama dengan catat jawaban offer, tanpa aktor | `hrms.ats.offer_accepted.v1` / `declined.v1` | Offer yang sudah berstatus itu dijawab "sudah diterima" tanpa tulisan | Ya |
| Akhiri lamaran yang masih berjalan pada permintaan yang berakhir | Per lamaran: audit pindah, tarik offer, batal wawancara yang ada | Event yang sama | Yang sudah berakhir dilewati | Ya |
| Catat / hapus publikasi lowongan | `ats.channel_post_recorded` / `_removed` | Tidak: catatan internal | Kunci formulir unik per (tenant, pencatat) | Ya |
| Catat / hapus biaya sumber | `ats.source_cost_recorded` / `_removed` | Tidak: catatan internal | Kunci formulir unik per (tenant, pencatat) | Ya |
| Unduh CSV laporan | `ats.report_exported` (bagian dan periode) | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Simpan pengaturan retensi | `ats.retention_settings_saved` (bulan, mode) | Tidak (konfigurasi) | Nilai yang sama tidak ditulis | Ya |
| Catat permintaan cabut persetujuan / hapus data | `ats.candidate_data_request_recorded`, beserta audit dari lamaran, wawancara, dan offer yang diakhiri | `hrms.ats.candidate_data_request_recorded.v1` | Permintaan sejenis yang masih menunggu tidak ditulis ulang | Ya |
| Batalkan catatan permintaan (juga karena persetujuan baru) | `ats.candidate_data_request_cancelled` | `hrms.ats.candidate_data_request_cancelled.v1` | Hanya yang masih menunggu | Ya |
| Buang data kandidat (`ats:retention`) | `ats.candidate_files_purged` / `_anonymized` / `_deleted` tanpa aktor (id dan cara) | `hrms.ats.candidate_data_removed.v1` | Diperiksa ulang di bawah kunci; berkas dihapus sebelum baris; yang sudah dibuang tidak jatuh tempo lagi | Ya, per kandidat |
| Unduh undangan `.ics`, buka papan pipeline, lamaran, Wawancara saya, talent pool | Tidak: tidak memuat kontak kandidat | Tidak (hanya baca) | Tidak perlu | Tidak perlu |
| Buat, ubah, hapus draf siklus kinerja | `performance.cycle_created` / `_updated` / `_removed` | `hrms.performance.cycle_created.v1` saat dibuat | Nama unik per tenant; kunci formulir unik per (tenant, pembuat); isi yang sama tidak ditulis ulang; hapus hanya draf | Ya |
| Majukan tahap siklus (salin kompetensi, ambil peserta, beri tahu) | `performance.cycle_advanced`, `performance.participants_added` | `hrms.performance.cycle_advanced.v1` | Kunci penasihat per siklus; tahap yang sama tidak diulang; hanya satu langkah maju; lonceng sekali per (siklus, karyawan) | Ya |
| Tambah atau keluarkan peserta | `performance.participants_added` / `participant_removed` | `hrms.performance.participants_changed.v1` | Yang sudah peserta dilewati; unik per (tenant, siklus, karyawan) | Ya |
| Atasan peserta mengikuti garis atasan | `performance.participant_manager_changed` (tanpa pelaku) | Tidak | Hanya bila berbeda; atasan baru diberi tahu sekali bila ada yang menunggu | Ya |
| Simpan atau arsipkan kompetensi; pilih kompetensi siklus | `performance.competency_saved` / `_archived` / `cycle_competencies_saved` | Tidak | Nama unik di antara yang dipakai; isi yang sama tidak ditulis ulang | Ya |
| Buat, ubah, hapus target (set yang sudah dikirim kembali draf) | `performance.goal_created` / `_updated` / `_removed` | `hrms.performance.goal_saved.v1` / `goal_removed.v1` | Kunci formulir unik per (tenant, pembuat); isi yang sama tidak ditulis ulang; kunci penasihat per set; yang punya check-in tidak dihapus | Ya |
| Ajukan set target | `performance.plan_submitted`; lonceng atasan | `hrms.performance.plan_submitted.v1` | Yang menunggu atau disetujui tidak ditulis ulang; bobot harus 100 | Ya |
| Setujui atau kembalikan set target | `performance.plan_approved` / `_returned`; riwayat dengan salinan target; lonceng pemilik | `hrms.performance.plan_approved.v1` / `plan_returned.v1` | Jawaban yang sama dua kali tidak diulang; hanya yang menunggu | Ya |
| Catat check-in (mengisi angka target) | `performance.checkin_recorded` | `hrms.performance.checkin_recorded.v1` | Kunci formulir unik per (tenant, penulis); berkas dihapus bila baris tidak jadi | Ya; berkas ditulis sebelum transaksi |
| Unduh bukti check-in | `performance.evidence_viewed` setiap kali | Tidak | Aman diulang | Satu tulisan |
| Pengingat kinerja (`performance:reminders`) | Tidak | Tidak | Kunci lonceng per (siklus, karyawan, periode) | Per lonceng |
| Usulkan atau tarik rekan penilai | `performance.peers_proposed` / `peer_withdrawn`; lonceng atasan | `hrms.performance.peers_proposed.v1` saat diusulkan | Yang sudah diusulkan dilewati; unik per (tenant, siklus, orang, rekan); kunci penasihat per siklus | Ya |
| Setujui atau tolak usulan rekan | `performance.peer_approved` / `peer_rejected`; lonceng orangnya | `hrms.performance.peer_decided.v1` | Jawaban yang sama tidak ditulis ulang | Ya |
| Buka atau tutup penilaian (bagian dari majukan tahap) | `performance.reviews_opened` / `reviews_closed` | Tidak (sudah `cycle_advanced`) | Penugasan unik per (siklus, orang, penilai, hubungan); draf tak terkirim dikosongkan saat ditutup | Ya, bersama majukan tahap |
| Simpan draf penilaian | Tidak | Tidak | Menimpa draf sebelumnya | Ya |
| Kirim penilaian | `performance.review_submitted`; untuk rekan dan bawahan tanpa pelaku dan hanya `cycle_id` | `hrms.performance.review_submitted.v1`, sama | Yang terkirim ditolak; kunci penasihat per siklus, sehingga tidak ada yang masuk sesudah ditutup | Ya |
| Penilai atasan mengikuti garis atasan selama penilaian | `performance.reviewer_changed` (tanpa pelaku) | Tidak | Hanya yang belum dikirim | Ya |
| HR membuka hasil seseorang | `performance.result_viewed` setiap kali | Tidak | Aman diulang | Satu tulisan |
| Jadwalkan 1-on-1; lonceng pasangannya | `performance.meeting_scheduled` | `hrms.performance.meeting_scheduled.v1` | Kunci formulir unik per (tenant, pembuat); kunci penasihat per pembuat | Ya |
| Ubah jadwal, agenda, atau catatan bersama; ubah status pertemuan | `performance.meeting_updated` / `meeting_status_changed` | Tidak | Nomor revisi menolak simpanan basi; isi atau status yang sama tidak ditulis ulang; lonceng per (pertemuan, tanggal, jam) | Ya |
| Simpan catatan pribadi atasan | `performance.private_note_saved`, tanpa isi | Tidak | Satu per (pertemuan, akun); isi yang sama tidak ditulis ulang | Ya |
| Tambah, ubah, atau ubah status action item | `performance.action_item_created` / `_updated` / `_status_changed` | `hrms.performance.action_item_saved.v1` | Kunci formulir unik per (tenant, pembuat); kunci penasihat per pertemuan; isi atau status yang sama tidak ditulis ulang | Ya |
| Kirim umpan balik atau kudos; lonceng penerima (dan atasannya) | `performance.feedback_given`, hanya nomor dan kelas | `hrms.performance.feedback_given.v1`, sama | Kunci formulir unik per (tenant, penulis); kunci penasihat per penulis | Ya |
| Hapus umpan balik atau kudos | `performance.feedback_removed` | Tidak | Yang sudah tidak ada menjawab 404 | Ya |
| Tambah, ubah, atau keluarkan anggota komite kalibrasi | `performance.committee_appointed` / `committee_dismissed`; lonceng anggota saat kalibrasi | Tidak | Satu per (siklus, karyawan); susunan yang sama tidak ditulis ulang; kunci penasihat per siklus; beku sesudah terbit | Ya |
| Simpan angka peserta saat masuk kalibrasi (bagian dari majukan tahap) | Tidak (sudah `reviews_closed` dan `cycle_advanced`) | Tidak | Hanya bila belum ada; unik per (tenant, siklus, karyawan) | Ya, bersama majukan tahap |
| Atasan mengisi potensi bawahan | `performance.potential_rated`, tanpa nilainya | Tidak | Nilai yang sama dari akun yang sama tidak ditulis ulang; hanya selama penilaian | Ya |
| Komite mengalibrasi seseorang | `performance.result_calibrated`, hanya nomor; alasan di `performance_calibrations` (disandikan) | `hrms.performance.result_calibrated.v1`, sama | Angka yang sama tidak ditulis ulang; nomor revisi menolak simpanan basi; kunci penasihat per siklus | Ya |
| Komite membuka rincian seseorang | `performance.calibration_viewed` setiap kali | Tidak | Aman diulang | Satu tulisan |
| Terbitkan hasil (bagian dari majukan tahap): tetapkan kotak 9-box, lonceng peserta | `performance.results_published` | `hrms.performance.results_published.v1` | Tahap yang sama tidak diulang; lonceng sekali per (siklus, karyawan) | Ya, bersama majukan tahap |
| Karyawan mengakui hasilnya | `performance.result_acknowledged`, tanpa tanggapan | `hrms.performance.result_acknowledged.v1`, sama | Sekali per hasil; isi yang sama diulang tidak apa-apa, isi lain ditolak | Ya |
| Unduh laporan kinerja CSV | `performance.report_exported` (bagian, siklus, cakupan) setiap kali | Tidak | Aman diulang | Satu tulisan |
| Buat, ubah pengaturan, arsipkan, atau hapus kursus (L&D) | `lms.course_created` / `_updated` / `_archived` / `_restored` / `_removed` | Tidak | Kunci formulir unik per (tenant, pembuat); isi yang sama tidak ditulis ulang; yang pernah terbit tidak bisa dihapus | Ya |
| Buat versi baru, buang draf, ubah bab atau materi | `lms.version_drafted` / `draft_discarded` / `content_changed` | Tidak | Satu draf per kursus (indeks unik parsial); kunci penasihat per kursus; versi terbit ditolak | Ya; berkas disimpan lebih dulu dan dihapus bila baris tidak jadi |
| Terbitkan versi | `lms.version_published` | `hrms.lms.course_published.v1` | Hanya draf; tanpa materi ditolak | Ya, lalu penugasan aturan |
| Tambah atau hapus aturan penugasan | `lms.rule_added` / `rule_removed` | Tidak | Aturan yang sama ditolak; unik per (tenant, kursus, jenis, nama) | Ya |
| Penugasan dari aturan (`lms:assign`, simpan aturan, terbit) | `lms.course_assigned` (tanpa pelaku), sekali per kumpulan; lonceng per orang | `hrms.lms.course_assigned.v1` | Unik per (tenant, kursus, karyawan, putaran); yang sudah punya penugasan dilewati; kunci lonceng per penugasan | Ya per kursus |
| Tugaskan langsung atau batalkan penugasan | `lms.course_assigned` / `lms.enrollment_cancelled` | `hrms.lms.course_assigned.v1` saat ditugaskan | Yang sudah ditugasi dilewati; yang selesai tidak bisa dibatalkan | Ya |
| Pindahkan peserta yang belum selesai ke versi terbit terbaru: putaran baru dari awal dengan tenggat yang sama; penugasan lama ditutup dan disimpan sebagai riwayat (`moved_to_id`), kuis yang berjalan ditutup | `lms.enrollments_moved` (versi, karyawan, percobaan ditutup); lonceng per orang | Tidak ada | Yang sudah di versi terbaru tidak dipindahkan; versi yang disebut layar harus masih yang terbit | Ya |
| Denyut belajar | Tidak | Tidak | Kunci penasihat per karyawan; waktu dihitung server | Satu baris per (penugasan, materi) |
| Tandai materi selesai; kursus selesai | `lms.course_completed` saat kursus selesai | `hrms.lms.course_completed.v1`, sekali | Kunci penasihat per karyawan; tanggal selesai ditulis sekali | Ya |
| Tambah, ubah, arsipkan, atau pakai lagi soal | `lms.question_created` / `_updated` / `_archived` / `_restored`, hanya nomor | Tidak | Kunci formulir unik per (tenant, pembuat); isi yang sama tidak ditulis ulang | Ya |
| Simpan atau hapus kuis draf | `lms.quiz_saved` / `quiz_removed` | Tidak | Kunci penasihat per kursus; versi terbit ditolak; isi yang sama tidak ditulis ulang | Ya |
| Mulai percobaan kuis | `lms.quiz_started` | Tidak | Satu percobaan terbuka per penugasan (indeks unik parsial) dan kunci penasihat per karyawan: ditekan dua kali tetap satu | Ya |
| Kirim jawaban | `lms.quiz_submitted` (nomor percobaan, persen, lulus) | Tidak | Kiriman pertama yang berlaku; lewat batas waktu ditolak | Ya, bersama kursus selesai dan sertifikat |
| Percobaan berakhir karena waktu (saat dibuka, dikirim, atau `lms:daily`) | `lms.quiz_expired` (tanpa pelaku); lonceng L&D bila percobaan habis | Tidak | Hanya percobaan yang masih terbuka | Ya |
| Beri satu percobaan tambahan (L&D) | `lms.attempt_granted` | Tidak | Membawa jumlah percobaan yang tampil di layar: ditekan dua kali tetap satu | Ya |
| Terbitkan sertifikat (saat kursus selesai) | `lms.certificate_issued`, tanpa nomor seri | `hrms.lms.certificate_issued.v1`, tanpa nomor seri | Satu per penugasan; nomor seri unik | Ya, bersama kursus selesai |
| Unduh sertifikat PDF | `lms.certificate_downloaded` | Tidak | Aman diulang | Satu tulisan |
| Tugaskan ulang sebelum sertifikat berakhir (`lms:daily`) | `lms.course_assigned` (tanpa pelaku) | `hrms.lms.course_assigned.v1` | `renewed_on` diisi sekali per sertifikat; satu penugasan per putaran | Ya per sertifikat |
| Ingatkan tenggat atau eskalasi terlambat (`lms:daily`) | `lms.deadline_reminded` / `overdue_escalated` | Tidak | Sekali per penugasan (`reminded_on`, `escalated_on`); kunci lonceng per tenggat | Ya per penugasan |
| Unduh laporan belajar CSV | `lms.report_exported` (bagian, cakupan) setiap kali | Tidak | Aman diulang | Satu tulisan |
| Sertifikasi metrik (`analytics.manage`) | `analytics.metric_certified` (kunci dan versi; tanpa nilai dan tanpa isi catatan) | `hrms.analytics.metric_certified.v1` (kunci, versi, kelas) | Satu baris per (tenant, metrik); mensertifikasi versi yang sama dua kali tidak menulis apa pun; giliran per tenant; pemilik harus ada dan bukan penyertifikasi, kecuali satu-satunya pemegang `analytics.manage` dengan catatan validasi; `payroll`/`legal` butuh catatan | Ya |
| Tetapkan pemilik metrik | `analytics.metric_owner_assigned` (kunci, pemilik lama dan baru) | Tidak: bukan perubahan angka | Pemilik yang sama tidak ditulis; hanya pemegang izin analytics di tenant; sertifikasi tidak berubah | Ya |
| Pensiunkan metrik | `analytics.metric_retired` (kunci, versi) | Tidak: metrik hilang dari tampilan, tidak ada angka yang berubah | Yang sudah pensiun tidak ditulis ulang; run lama tetap menunjuk versinya; disertifikasi lagi untuk memakainya kembali | Ya |
| Ubah pengaturan analytics | `analytics.settings_saved` (nama pengaturan yang berubah, tanpa nilainya) | Tidak | Nilai yang sama tidak ditulis; ambang privasi di bawah 3 ditolak | Ya |
| Simpan laporan khusus (`analytics.view`; menyimpan yang `shared` butuh `analytics.manage`) | `analytics.report_saved` (id laporan, nama, versi, jumlah bidang; tanpa nilai filter) | `hrms.analytics.report_saved.v1` (id laporan, versi, dataset, kelas, visibilitas; tanpa nama dan filter), hanya saat versi baru dibuat | Isi yang sama dengan versi terakhir tidak menambah versi; ganti nama saja tidak membuat versi dan tidak menerbitkan event; giliran per tenant (`pg_advisory_xact_lock`); `(definition_id, version)` unik; bidang di luar allowlist, filter salah jenis, atau himpunan > 200 nilai ditolak sebelum menulis; milik orang lain atau tenant lain tidak ada (404) | Ya |
| Bagikan atau tarik kembali laporan (`analytics.manage` bagi yang `shared`) | `analytics.report_shared` (id laporan, visibilitas lama dan baru) | Tidak: tidak ada angka yang berubah | Hanya pemilik; visibilitas yang sama tidak ditulis; `shared` ditolak bila pemilik tidak lagi memegang `analytics.manage` | Ya |
| Arsipkan laporan | `analytics.report_archived` (id laporan, versi terakhir) | Tidak | Pemilik, atau pemegang `analytics.manage` untuk yang `shared`; yang sudah diarsipkan tidak ditulis ulang; versi dan run lama tetap | Ya |
| Baca dataset dan hitung metrik (`analytics.view`) | Tidak ada untuk angka agregat; audit `analytics.dataset_read` hanya untuk dataset berklasifikasi `confidential` ke atas, dan dibangun di K6 bersama jalur laporannya (dataset kehadiran, cuti, dan lembur K3 termasuk yang berklasifikasi `confidential`) | Tidak | Hanya baca: tanpa tulisan, aman diulang; lingkup diturunkan ulang tiap panggilan, juga di job | Tidak perlu |
| Jalankan laporan: pratinjau (`analytics.view`) | `analytics.report_run` (id run, id laporan, versi, dataset, jenis `preview`, status, jumlah baris; tanpa nilai dan tanpa filter) | Tidak | Sinkron, paling banyak 50 baris, tanpa berkas; lingkup diturunkan saat itu juga; laporan yang tidak boleh dibuka pemohon atau milik tenant lain tidak ada (404); payroll yang belum tersertifikasi ditolak; baris run dan audit ditulis dalam satu transaksi | Ya |
| Jalankan laporan: antre (`analytics.view`) | Tidak saat antre (belum ada hasil); audit ditulis saat run selesai | Tidak | Baris run `queued` ditulis lalu job diantre sesudah transaksi; antrean yang menolak membuat run `failed` ("gagal diantre"); lewat API, `Idempotency-Key` wajib dan jawaban `202` yang sama diulang tanpa run kedua | Ya |
| Kerjakan run (job `analytics:run-report`, tanpa pengguna di permintaan) | `analytics.report_run` atas nama pemohon (id run, id laporan, versi, dataset, jenis, status, jumlah baris), ditulis dalam transaksi yang sama dengan status akhir | Tidak | Klaim dengan kunci baris: run yang sudah tidak `queued` dilewati; lingkup diturunkan lagi dari izin saat ini (dicabut → `failed` tanpa berkas); versi divalidasi ulang terhadap allowlist; berkas ditulis ke vault lebih dulu dan dihapus lagi bila status akhir gagal tersimpan; galat tak terduga menjadi `failed` dengan kalimat tetap | Ya |
| Bersihkan keluaran (`analytics:purge-outputs`, harian, tiap tenant) | Tidak ada (tindakan sistem; baris run berubah `expired`, tanpa nilai) | Tidak | Hanya run `succeeded` yang berkasnya sudah lewat `output_expires_at`; berkas dihapus lalu baris ditandai; baris run dan audit-nya tetap; boleh diulang | Per baris |
| Ajukan ekspor laporan (`analytics.view`; `analytics.export` bagi kelas `confidential` dan `sensitive`) | `analytics.report_export_requested` (id grant, id run, kelas, format, keperluan; tanpa nilai) | Tidak (katalog event K11) | Hanya untuk run milik pengaju yang `succeeded` dan masih berberkas (lainnya 404); keperluan wajib dan paling banyak 200 karakter bagi `confidential`/`sensitive`; `internal` langsung disetujui dan berlaku 24 jam; persetujuan hanya bila kelasnya meminta; grant dan audit satu transaksi; lewat API `Idempotency-Key` wajib dan ulangan mendapat jawaban yang sama | Ya |
| Setujui atau tolak ekspor laporan (`employees.sensitive` dan `analytics.export`, bukan pengaju) | `analytics.report_export_approved` / `analytics.report_export_rejected` (id grant, id run, kelas; tanpa nilai) | Tidak | Pengaju tidak dapat menyetujui permintaannya sendiri; penyetuju tanpa kedua izin ditolak; hanya permintaan yang masih menunggu (`UPDATE ... WHERE decision = 'pending'`), yang kedua kalinya ditolak; berlaku 24 jam sejak disetujui; bel ke pengaju | Ya |
| Cabut grant ekspor (penyetuju atau `audit.manage`) | `analytics.report_export_revoked` (id grant, id run) | Tidak | Hanya grant yang belum dicabut dan belum terpakai; yang sudah dicabut tidak ditulis ulang; setelah dicabut unduhan ditolak dan tercatat | Ya |
| Unduh ekspor laporan (pengaju grant) | `analytics.report_export_downloaded` (id grant, id run, kelas, format, jumlah baris, keperluan; tanpa nilai), ditulis dalam transaksi yang sama dengan klaim grant | Tidak | Klaim atomik `download_count < max_downloads AND revoked_at IS NULL AND expires_at >= sekarang`: unduhan kedua, grant kedaluwarsa atau dicabut ditolak; akun pengaju disuspend, dihapus, dicabut dari tenant, atau tanpa izin ekspor ditolak; kegagalan menulis audit membatalkan klaim dan berkas tidak diserahkan; berkas diberi watermark; peringatan ke pemegang `audit.view` (kelas `sensitive`, unduhan kedua ditolak, di luar jam kerja) sesudah transaksi | Tidak (sekali pakai) |
| Penolakan unduhan ekspor laporan | `analytics.report_export_refused` (id grant, id run, alasan; tanpa nilai) | Tidak | Ditulis untuk grant yang ditemukan dan milik pemanggil; grant orang lain atau tenant lain 404 tanpa catatan | Per percobaan |
| Catat koreksi audit (`audit.manage`) | `audit.correction_recorded` (id baris, jenis; tanpa alasan) | Tidak (katalog event K11) | Alasan wajib 1 sampai 500 karakter; baris asli harus ada di tenant yang sama (lainnya tidak ada); tiap panggilan menambah satu baris, tidak ada upsert | Ya: baris koreksi + audit |
| Atur masa simpan (`audit.manage`) | `audit.retention_set` (kategori, tahun, tahun sebelumnya) | Tidak | Minimum 5, maksimum 50 tahun; nilai yang sama tidak menulis apa pun; upsert per `(tenant, kategori)` di bawah kunci tenant | Ya |
| Tahan legal hold (`audit.manage`) | `audit.legal_hold_placed` (id, jenis lingkup; tanpa alasan) | Tidak | Lingkup objek, aktor, atau rentang waktu yang sah; alasan wajib; hold boleh tumpang tindih | Ya |
| Lepas legal hold (`audit.manage`) | `audit.legal_hold_released` (id, jenis lingkup; tanpa alasan) | Tidak | Alasan wajib; hanya hold yang masih berlaku (`UPDATE ... WHERE released_at IS NULL`), melepas dua kali ditolak | Ya |
| Baca jejak, rantai, aturan, hold, laporan "dapat dibuang" (`audit.view`) | Tidak (keputusan K9, lihat paragraf K9) | Tidak | Hanya baca; setiap baris lewat `mask`; tanpa tulis | Tidak perlu |
| Pindai akses (`analytics:scan-access`, sistem) | Tidak: baris temuan adalah catatannya; tanpa aktor manusia dan tanpa satu baris per akses yang dibaca | Tidak (katalog event K11) | Satu baris per `(tenant, aturan, aktor, jendela)`; memindai jendela yang sama lagi tidak menambah apa pun; bel `high` sekali per temuan (kunci `anomaly:<id>`) | Ya: temuan baru dan bel dalam satu transaksi per tenant |
| Akui temuan (`audit.manage`) | `analytics.anomaly_acknowledged` (id temuan, aturan; tanpa catatan) | Tidak | Catatan wajib 1 sampai 500 karakter; hanya temuan `open` (`UPDATE ... WHERE status = 'open'`), memutuskan dua kali ditolak | Ya: status dan audit |
| Abaikan temuan (`audit.manage`) | `analytics.anomaly_dismissed` (id temuan, aturan; tanpa catatan) | Tidak | Sama dengan mengakui | Ya |
| Atur ambang anomali (`analytics.manage`) | `analytics.settings_saved` (nama yang berubah, tanpa nilai) | Tidak | Batas: lonjakan 10 sampai 200, cakupan 10 sampai 500, penolakan 2 sampai 20; nilai yang sama tidak menulis apa pun | Ya |
| Baca temuan dan audit hak akses (`audit.view`) | Tidak (hanya baca) | Tidak | Hanya baca | Tidak perlu |

Setiap perubahan data karyawan (tambah, ubah, profil sendiri, import, penerapan terjadwal, hapus, identitas) juga menulis satu baris `employee_history` dalam transaksi yang sama: field, nilai sebelum dan sesudah (terenkripsi; data identitas hanya nama field), tanggal berlaku, alasan, sumber, dan pelaku. Ubah, hapus, dan identitas mewajibkan alasan; tanggal berlaku tidak boleh di masa depan.

Data identitas (NIK, NPWP, BPJS, PTKP, rekening) ada di tabel `employee_identities`, terpisah dari `employees`, sehingga tidak ikut daftar, export karyawan, atau event; hanya export identitas yang membawanya. Isinya terenkripsi dengan `APP_KEY`; `nik_index` adalah HMAC per tenant untuk menolak NIK ganda di antara karyawan yang tidak Berhenti.

### Fondasi platform (Task 001)

| Aturan | Penerapan |
|---|---|
| Audit hanya bertambah | Trigger di database tenant menolak `UPDATE`, `DELETE`, dan `TRUNCATE` pada `audit_events` |
| Isi audit | `tenant_id`, `actor_user_id` dan `actor_sub`, `action`, `subject`, `correlation_id`, `causation_id` (satu per request, ikut ke job), dan `purpose` (K8: keperluan, kosong bila akses itu tidak memintanya; hanya diisi `audit::record_access`, sedangkan `record` dan `record_change` tidak berubah tanda tangannya). Indeks `(tenant_id, action, id)`, `(tenant_id, actor_sub, id)`, `(tenant_id, correlation_id)` untuk pembaca dan deteksi anomali; trigger di atas tetap menolak `UPDATE`, `DELETE`, dan `TRUNCATE` sesudah migrasi itu |
| Taksonomi audit | Kategori (`change`, `decision`, `access`, `export`, `security`, `integration`, `system`) **tidak disimpan di baris**; ia diturunkan saat baca dari nama aksi oleh `analytics/domain/taxonomy.rs` (aturan kata kerja ditambah tabel pengecualian dan label Indonesia per aksi), sehingga baris lama dan baru berbagi satu taksonomi. Tabel sensitif `SENSITIVE_ACTIONS` dan `SENSITIVE_ELSEWHERE` milik `employees` **disalin sebagai literal** di sana (`analytics` tidak mengimpor enum domain lain) dan sebuah tes membaca sumber `employees` untuk membuktikan keduanya sama. Tes pemindaian membaca semua literal aksi di `src/domains/*/domain/events.rs` dan gagal bila ada yang tanpa kategori atau label; aksi baru tidak dapat masuk tanpa klasifikasi |
| Pembaca jejak dan tata kelola (K9) | `read_trail` (`audit.view`; semua keluaran lewat `mask`) dan `govern_audit` (`audit.manage`: koreksi, masa simpan, legal hold). **Tidak ada penghapusan audit oleh aplikasi**: tidak ada `DELETE` atas `audit_events` di kode `analytics` maupun `shared/audit` (tes memindai sumber), `disposable_report` hanya menghitung, dan trigger append-only tetap menolak `UPDATE`, `DELETE`, `TRUNCATE` sesudah migrasi `create_audit_governance`. Pelepasan fisik adalah prosedur DBA (`docs/05_Operations`, K21) |
| Anomali akses (K10) | `analytics:scan-access` memindai `audit_events` (hanya baca, jendela waktu, indeks aksi) dengan tujuh aturan tetap dan menyimpan temuan; tidak ada pemblokiran akun otomatis dan tidak ada skor pembelajaran mesin (D11). Temuan `high` memberi bel ke pemegang `audit.view`; mengakui atau mengabaikan butuh `audit.manage` dan catatan | 
| Log ekspor | Use case baca-saja `analytics/application/services/read_export_log.rs` (`audit.view`) menyatukan `export_requests` (identitas dan laporan: siapa, kapan, keperluan, id run, keputusan) dengan baris audit berkategori `export` (siapa, kapan, keperluan bila ada, jumlah baris), lewat port `Trail` yang dilayani `infrastructure/postgres_audit_reader.rs` (selalu terikat `TenantScope`). Ekspor berisi baris per orang berkelas sensitif yang tidak lewat gerbang ditandai temuan "belum melalui gerbang". Belum ada handler, rute, atau halaman (K17/K18) |
| Kebijakan nilai | `meta` menyebut apa yang berubah, bukan nilainya; yang disimpan hanya pengenal, filter export, dan keperluan yang ditulis pengekspor data identitas. Untuk perubahan data karyawan, identitas, izin, dan tautan akun, `before_hash` dan `after_hash` menyimpan sidik jari data sebelum dan sesudahnya: HMAC-SHA256 berkunci `APP_KEY`, berbeda di tiap tenant; nilainya sendiri tidak disimpan. Import menyidik semua data yang diubah berkas itu sekaligus. Baca, export, undangan, dan pencabutan akses tidak punya sidik. Setelah `APP_KEY` diganti, sidik lama hanya bisa dibandingkan sesamanya |
| Envelope event v1 (K11) | `shared/events/envelope.rs`: `Envelope::of(&OutboxEvent)` membangun envelope `spec_version = "1"` dengan `event_id`, `name` (`hrms.<domain>.<aksi>.v<N>`), `version` (diturunkan dari sufiks `.v<N>`; kolom `outbox_events.event_version` memuatnya, baris lama diturunkan dari nama saat dibaca), `tenant_id` (ID publik), `occurred_at`, `correlation_id`, `causation_id` (kolom baru; satu per request, ikut ke job), `actor_sub`, `subject`, `payload`, dan `schema` (penunjuk ke katalog, `urn:hrms:event:<name>`). `Envelope::to_json` adalah badan yang dikirim relay: bidang lama (`event_id`, `name`, `tenant_id`, `subject`, `occurred_at`, `correlation_id`, `actor_sub`, `payload`) tetap sama dan tanda tangan (`timestamp.body`) tidak berubah, jadi penerima lama tidak rusak; bidang baru hanya ditambahkan. `publish` menolak nama tanpa sufiks versi dan mengisi `causation_id` dan `event_version`. Migrasi tenant `add_envelope_to_outbox_events` menambah kedua kolom (boleh kosong, tanpa kunci asing, tanpa mengubah baris lama) |
| Katalog event (K11) | `shared/events/catalog.rs` mendaftar tiap nama event yang diterbitkan: versi, deskripsi, **kunci payload yang dijanjikan**, dan kelas data (`operational`, `personal`, `financial`). Payload tidak memuat teks bebas (alasan, catatan, isi lampiran): daftar kunci terlarang dijaga tes, dan satu-satunya pengecualian yang tertulis adalah `reason` pada `hrms.payroll.cutoff_reopened.v1` (v1 yang sudah terbit sebelum katalog; pemilik memutuskan `.v2`). Tes pemindaian sumber membaca semua literal `"hrms.….v<N>"` di `src` (selain tes dan katalog itu sendiri) dan gagal bila ada nama yang tidak ada di katalog atau katalog memuat nama yang tidak diterbitkan; nama versi yang bukan event outbox (kontrak ekspor payroll, versi aturan, deklarasi, kontrak penyedia, ping, pembaca struk) didaftar terpisah di `LABELS`. Event baru tanpa entri katalog membuat tes gagal. Daftar yang sama ada di `openapi_hrms_core.yaml` (`x-hrms.events`) dan sebuah tes mencocokkannya |
| Kebijakan versi event (K11) | Nama membawa versi (`.v1`). Menambah kunci payload yang boleh diabaikan penerima = tetap `.v1` dan kunci masuk katalog. Mengubah arti atau membuang kunci = nama baru `.v2`, dan `.v1` tetap diterbitkan sepanjang masa transisi yang ditulis di entri katalog; event tidak pernah dipakai ulang dengan arti lain |
| Relay outbox | `shared/events/relay.rs` mengirim isi `outbox_events` tiap tenant ke `HRMS_WEBHOOK_URL` setiap menit (`outbox:relay`); badan dibangun `Envelope::to_json`. Berurutan per tenant, sedikitnya sekali; gagal dicoba lagi dengan jeda 1, 2, 4 … 60 menit dan setelah 10 kali disisihkan (`failed_at`) sampai `outbox:retry`. Tanpa URL, event tetap menunggu |
| Yang disisihkan (K14) | `shared/events/dead_letters.rs`: `failed_events`, `failed_event`, `retry_event`, `discard_event` atas `outbox_events` yang `failed_at`, dan `record_discard`/`discarded_ids` atas `dead_letter_actions`; `retry_failed` (`outbox:retry`) dan `outbox:status` melewati yang dibuang. `shared/notifications`: `failed_deliveries`, `failed_delivery`, `retry_delivery`, `discard_delivery` (status `discarded`). Keduanya tidak mengenal domain |
| Event terbit untuk rekonsiliasi (K15) | `shared/events/outbox.rs`: `published_between` (event yang sudah disebar dalam jendela, paling lama dibaca dulu) dan `events_by_ids`; hanya baris tenant aktif. `integrations` memakainya lewat port `PublishedEvents` |
| Fan-out webhook (K12) | `shared/events/fanout.rs`: trait `Fanout`. Sesudah pengiriman global (perilakunya tidak berubah), `relay` menandai `outbox_events.fanned_out_at` sambil membuat pengiriman per langganan yang cocok, dalam satu transaksi per event, di bawah kunci tenant yang sama; berjalan juga bila `HRMS_WEBHOOK_URL` kosong |
| Database tertinggal migration | Dianggap belum siap: `503` |
| Transport database produksi | Aplikasi tidak mau boot bila `TENANCY_DB_SSLMODE` bukan `verify-full` |
| Webhook tanda tangan | `POST /api/v1/hrms/integrations/webhooks/{provider}` tanpa sign-in: HMAC-SHA256 berkunci `HRMS_ESIGN_WEBHOOK_SECRET` atas `timestamp.event_id.body`, toleransi 300 detik, throttle. Tanpa secret, atau provider lain, `404`. K13: yang lolos ditulis ke `inbox_events` (badan tersegel), dijawab `202` (`200 duplicate` bila sudah ada), lalu diproses async oleh konsumen terdaftar (§3.1.3) |
| Route data | `src/testing/routes_tests.rs`: setiap route selain login, event SSO, webhook tanda tangan, mesin absensi, dan pilih organisasi harus di balik sign-in terverifikasi dan `resolve_workspace`; `/iclock/*` hanya dibatasi throttle dan diakui lewat nomor seri (lihat [rancangan](../superpowers/specs/2026-12-15-penerima-adms-dan-connector-design.md)); route `/api/v1/hrms/*` di balik `resolve_bearer_workspace` dan throttle |
| API bearer | `GET /api/v1/hrms/context` dan `/api/v1/hrms/employees` (daftar, profil, tambah, ubah, hapus, import, export, akses login, ajukan perubahan kerja) serta `POST /api/v1/hrms/organization/reporting-lines`, `POST /api/v1/hrms/reports/{report}/runs`, dan `GET /api/v1/hrms/reports/{report}/runs/{run}` (run laporan khusus; pemohon hanya melihat run miliknya) di `routes/api.rs`. Token akses diperiksa ke userinfo SSO-AUTH pada setiap panggilan, tanpa session dan tanpa cache; `aud` harus client HRMS. Organisasi hanya dari token: tanpa organisasi `403 no_tenant`, lebih dari satu `409 multiple_tenants`. Semua error berbentuk `{error:{code,message,fields?},correlation_id}` (`shared/errors`, `api_errors`) dengan `Cache-Control: no-store`. Dibatasi 60 panggilan per menit. Setiap tulisan wajib `Idempotency-Key`: panggilan yang sama dijawab ulang dari `idempotency_keys` (`shared/events/idempotency.rs`), kunci yang sama untuk isi lain ditolak `409`, dan hanya keberhasilan yang disimpan |
| Konteks di frontend | `shared/composables/useWorkspace.ts`; alamat tanpa domain di `shared/api/routes.ts` |

Mutation platform tidak masuk `audit_events` milik HRMS, kecuali lepas tautan karyawan:

| Mutation | Audit | Event outbox | Idempotency | Transaksi |
|---|---|---|---|---|
| Sinkron akun saat sign-in | Tidak: data pusat, sumbernya SSO-AUTH | Tidak | `update_or_create` per `sub` | Per tulisan |
| Akun disuspend | Tidak: dicatat platform | Tidak | Menulis nilai yang sama | Satu tulisan |
| Akun dihapus | `employee.account_unlinked` per karyawan yang tertaut | Tidak | Aman diulang; anonimisasi terakhir | Per tenant |
| Cermin tenant dan membership | Tidak: observasi, bukan otorisasi | Tidak | Baris yang ada dipakai ulang | Per tulisan |
| Peran awal pada kunjungan pertama | Tidak: turunan dari membership platform | Tidak | Hanya saat pertama kali | Ya |
| Pilih organisasi | Tidak: hanya session | Tidak | Menulis nilai yang sama | Tidak perlu |

### Yang belum dipenuhi (§7 dan §9)

- Dari `openapi_hrms_core.yaml` yang dilayani: `/context`, `/employees` (termasuk `employment-changes`), `/organization/reporting-lines`, dan tiga tulisan `/attendance`. Belum ada tes yang mencocokkan router dengan OpenAPI; tes kontrak yang ada mencocokkan alamat frontend dengan router.
- `shared/errors` baru berisi bentuk error API, `shared/notifications` berisi lonceng di dalam aplikasi dan email sebagai saluran kedua (status, coba ulang, dan kirim ulang di `notification_deliveries`; push belum ada); komponen `feedback/` baru `Notice` dan `ConfirmDialog`.
- Fake clock belum dipakai pada tes service.
