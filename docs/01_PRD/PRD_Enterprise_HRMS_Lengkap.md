# PRODUCT REQUIREMENTS DOCUMENT (PRD)
## Sistem Enterprise Cloud HRMS (Mekari Talenta-Parity Architecture)

**Versi Dokumen:** 2.0 (Comprehensive Release)  
**Tanggal:** 13 Desember 2026  
**Klasifikasi:** Internal Engineering & Product Specification  

> **Canonical design notice:** Dokumen ini adalah katalog functional target. Traceability wajib untuk Q1–Q100 berada di [Discovery Requirements Traceability](./Discovery_Requirements_Traceability_100.md). Untuk identity, tenant, app access, provisioning, dan service boundary, SSO-AUTH adalah source of truth; `company_id`/`branch_id` tidak boleh ditafsirkan sebagai pengganti `Tenant.public_id`.

---

## 1. Ringkasan Eksekutif & Tujuan Produk

### 1.1 Latar Belakang
Perusahaan modern di Indonesia membutuhkan sistem manajemen sumber daya manusia (*Human Resource Management System* / HRMS) terpadu yang tidak hanya mencatat administrasi karyawan, tetapi juga mengotomatiskan operasional harian, memfasilitasi pengembangan talenta, mematuhi regulasi ketenagakerjaan Indonesia (UU Cipta Kerja, PP No. 35 Tahun 2021, UU Perlindungan Data Pribadi / UU PDP), serta terhubung langsung tanpa hambatan (*zero-friction*) ke mesin kalkulasi *Payroll* dan PPh 21.

### 1.2 Tujuan Utama Produk
1. **Single Source of Truth:** Menyatukan seluruh data siklus hidup karyawan (*hire-to-retire*) dalam satu basis data relasional yang teraudit.
2. **Otomatisasi Operasional & Kepatuhan:** Menghilangkan perhitungan manual absensi, lembur, kuota cuti, dan gaji prorata.
3. **Pemberdayaan Karyawan (ESS):** Memangkas beban administratif tim HR hingga 70% melalui aplikasi mandiri berbasis web dan mobile (iOS/Android).
4. **Integritas Payroll Bridge:** Menjamin 100% variabel kehadiran, lembur, cuti tidak dibayar, klaim, dan cicilan kasbon masuk ke mesin penggajian secara akurat dan terkunci (*locked*) saat periode *cut-off*.

### 1.3 User Personas & Hak Akses (RBAC)
* **Super Admin:** Akses penuh ke seluruh pengaturan perusahaan, struktur entitas, kebijakan, dan *audit trail*.
* **HR Admin (Pusat / Cabang):** Mengelola master data karyawan, kontrak, absensi, cuti, lembur, dan *cut-off payroll* sesuai lingkup cabang (*branch scope*).
* **Line Manager / Supervisor:** Menyetujui pengajuan tim bawahan langsung/tidak langsung, mengatur jadwal *shift*, memantau *1-on-1*, dan mengisi evaluasi kinerja.
* **Employee (Karyawan):** Mengakses fitur *Employee Self-Service* (absensi GPS/selfie, pengajuan cuti/lembur/klaim, unduh slip gaji/1721-A1, mengikuti LMS).
* **Finance / Payroll Admin:** Mengakses *Payroll Sync Staging*, laporan biaya lembur, *reimbursement*, dan integrasi akuntansi (ERP/Jurnal).
* **Recruiter & L&D Admin:** Mengelola lowongan, *pipeline* kandidat (ATS), *onboarding*, dan kurikulum pelatihan (LMS).

---

## 2. Spesifikasi Kebutuhan Fungsional (Functional Requirements)

### MODUL 1: Core HR & Manajemen Database Karyawan

#### HR-01: Employee Master Profile & Digital Filing
* **Deskripsi:** Penyimpanan profil induk karyawan secara terpusat dan terenkripsi.
* **Aturan Bisnis:**
  * Data wajib: Nomor Induk Karyawan (`employee_code` unik per perusahaan), Nama Lengkap, NIK (16 digit terenkripsi), Email Korporat/Pribadi, Tanggal Bergabung (`join_date`), Status Karyawan (`PROBATION`, `PKWT`, `PKWTT`, `INTERN`, `FREELANCE`), Status PTKP (`TK/0` s.d. `K/3`), NPWP, Nomor BPJS Kesehatan, Nomor BPJS Ketenagakerjaan, dan Rekening Bank.
  * Mendukung penyimpanan dokumen digital (PDF/JPG/PNG) dengan metadata kategori (`KTP`, `NPWP`, `KK`, `CONTRACT`, `SP1`, `SP2`, `SP3`, `KITAS`, `PASSPORT`) dan tanggal kedaluwarsa (`expiry_date`).
* **Acceptance Criteria:**
  * Sistem menolak duplikasi `employee_code` dan NIK aktif dalam satu `company_id`.
  * Kolom sensitif (NIK, NPWP, Nomor Rekening) ditampilkan dalam format *masked* (`3201********0004`) bagi pengguna tanpa izin khusus.

#### HR-02: Dynamic Organization Chart
* **Deskripsi:** Visualisasi struktur organisasi interaktif berbasis hierarki pelaporan dan unit kerja.
* **Aturan Bisnis:**
  * Struktur terbentuk otomatis dari relasi `manager_id` pada tabel `employees`, dikelompokkan berdasarkan `branch_id` (Cabang), `department_id` (Divisi/Departemen), dan `job_position_id` (Jabatan & Level).
  * Mendukung matriks pelaporan ganda (*solid line* untuk atasan langsung dan *dotted line* untuk manajer proyek/fungsional).
* **Acceptance Criteria:**
  * Perubahan `manager_id` atau `department_id` langsung memperbarui bagan organisasi dan rute *approval* pengajuan baru secara *real-time*.

#### HR-03: Employee Lifecycle & Movement Tracking
* **Deskripsi:** Pencatatan riwayat perubahan status dan posisi karyawan secara kronologis tanpa menimpa histori lama.
* **Aturan Bisnis:**
  * Setiap perubahan status (Pengangkatan karyawan tetap, Perpanjangan PKWT, Promosi jabatan, Mutasi cabang/departemen, Demosi, Terminasi/Resign) wajib memiliki `effective_date` dan `reason`.
  * Jika `effective_date` terjadi di tengah periode penggajian, sistem menandai karyawan tersebut untuk perhitungan gaji prorata (*prorated salary*) di modul Payroll Sync.
* **Acceptance Criteria:**
  * Riwayat karier tampil sebagai *timeline* kronologis di profil karyawan dan tidak dapat dihapus (hanya dapat dibatalkan melalui entri koreksi berstatus *audit log*).

#### HR-04: Document Template & E-Signature (Integrasi Mekari Sign)
* **Deskripsi:** Pembuatan dokumen HR otomatis berbasis variabel dan penandatanganan digital tersertifikasi.
* **Aturan Bisnis:**
  * Admin dapat membuat *template* HTML/DOCX dengan *placeholder* dinamis seperti `{{full_name}}`, `{{nik}}`, `{{job_title}}`, `{{start_date}}`, `{{end_date}}`, `{{base_salary}}`.
  * Dokumen kontrak atau surat peringatan dapat dikirim ke API penyedia TTE tersertifikasi Kominfo (Mekari Sign) dengan urutan penanda tangan (HR Manager -> Karyawan).
* **Acceptance Criteria:**
  * Status dokumen diperbarui otomatis via *webhook* (`DRAFT` -> `SENT` -> `VIEWED` -> `SIGNED`) dan salinan PDF bermeterai/TTE tersimpan otomatis ke `employee_documents`.

#### HR-05: Company Asset Management
* **Deskripsi:** Pelacakan inventaris aset perusahaan yang dipinjamkan kepada karyawan.
* **Aturan Bisnis:**
  * Mencatat kode aset, kategori (Laptop, Ponsel, Kendaraan, Kartu Akses), nomor seri, tanggal serah terima, dan kondisi fisik.
  * Saat status karyawan berubah menjadi `RESIGNED` atau `TERMINATED`, sistem memunculkan *blocker/warning* pada *checklist offboarding* jika masih ada aset berstatus `ASSIGNED`.

#### HR-06: Automated Reminders & Notification Engine
* **Deskripsi:** Penjadwal otomatis (*cron job*) untuk peringatan tenggat waktu HR.
* **Aturan Bisnis:**
  * Mengirim notifikasi (In-App & Email) pada H-30, H-14, H-7, dan H-1 untuk: berakhirnya kontrak PKWT, akhir masa *probation*, kedaluwarsa KITAS/Paspor TKA, dan ulang tahun karyawan.

---

### MODUL 2: Time & Attendance (Manajemen Kehadiran & Waktu)

#### TA-01: Live Attendance (GPS Geofencing & Biometric Selfie)
* **Deskripsi:** Pencatatan kehadiran *real-time* melalui aplikasi mobile untuk karyawan WFO, WFH, dan pekerja lapangan.
* **Aturan Bisnis:**
  * Validasi koordinat GPS menggunakan formula Haversine terhadap titik koordinat cabang/lokasi proyek yang diizinkan (`geofence_radius_meters`, misal radius 50m–200m).
  * Wajib mengambil foto wajah langsung (*live camera capture*, tidak boleh unggah dari galeri) dengan deteksi *liveness* dan *anti-mock GPS check*.
  * Untuk pekerja lapangan (*roaming*), admin dapat mengaktifkan mode *Flexible Location* (mencatat koordinat tanpa pembatasan radius).
* **Acceptance Criteria:**
  * Jika jarak karyawan melebihi radius *geofence* pada mode WFO, tombol *Clock-In* tertolak dengan pesan jarak aktual (misal: *"Anda berada 340m di luar radius kantor"*), kecuali karyawan mengajukan *Attendance Request* dengan alasan khusus.

#### TA-02: Integrasi Mesin Absensi Fisik (Biometric Sync)
* **Deskripsi:** Sinkronisasi log kehadiran dari perangkat keras *fingerprint* atau *face recognition* kantor/pabrik.
* **Aturan Bisnis:**
  * Mendukung penarikan log via API/Webhook maupun *desktop sync agent* lokal yang memetakan `machine_user_pin` ke `employee_code`.
  * Log mentah (`raw_punches`) diproses oleh *Attendance Engine* untuk menentukan *First-In* dan *Last-Out* berdasarkan jadwal *shift* aktif karyawan.

#### TA-03: Flexible Shift & Roster Management
* **Deskripsi:** Pengaturan jadwal kerja reguler, *shift* bergilir (24 jam), maupun *split shift*.
* **Aturan Bisnis:**
  * Mendukung pengaturan `start_time`, `end_time`, `break_start`, `break_end`, `late_tolerance_minutes` (toleransi keterlambatan), dan flag `is_overnight` (untuk *shift* malam lintas hari, misal 22:00 – 06:00).
  * **Shift Swap:** Karyawan dapat mengajukan tukar jadwal dengan rekan satu departemen pada tanggal tertentu; jadwal baru berlaku setelah disetujui rekan terkait dan manajer.

#### TA-04: Time Off Engine (Manajemen Cuti & Izin)
* **Deskripsi:** Pengelolaan kebijakan cuti, saldo kuota, dan pengajuan izin secara digital.
* **Aturan Bisnis:**
  * Mendukung jenis cuti berbayar (*Paid Leave*: Cuti Tahunan, Cuti Menikah, Cuti Melahirkan 3 bulan, Cuti Haid, Cuti Duka) dan tidak berbayar (*Unpaid Leave*).
  * **Aturan Akrual:**
    * *Annual Upfront:* Kuota diberikan penuh di awal tahun/tanggal ulang tahun kerja.
    * *Monthly Accrual:* Kuota bertambah proporsional setiap bulan (misal 1 hari/bulan).
  * **Masa Tunggu & Carry-Over:** Mendukung kunci kuota sebelum 12 bulan masa kerja (`min_service_months = 12`) serta aturan sisa cuti hangus (*expired*) pada bulan tertentu (misal akhir Maret tahun berikutnya).
  * **Cuti Bersama Massal:** Admin dapat mengeksekusi pemotongan kuota cuti tahunan secara massal pada tanggal cuti bersama pemerintah.

#### TA-05: Overtime Management (Kalkulator Lembur PP 35/2021)
* **Deskripsi:** Pengajuan lembur digital dan konversi otomatis jam lembur sesuai hukum ketenagakerjaan Indonesia.
* **Aturan Bisnis:**
  * Mendukung pengajuan lembur sebelum jam kerja (*early overtime*), setelah jam kerja (*post overtime*), dan lembur pada hari libur/istirahat mingguan.
  * **Rumus Kalkulasi Otomatis (PP No. 35 Tahun 2021):**
    * **Hari Kerja Biasa:** Jam ke-1 dikali **1.5x** upah sejam; jam ke-2 dan seterusnya dikali **2x** upah sejam.
    * **Hari Istirahat Mingguan / Libur Nasional (Sistem 5 Hari Kerja):** 8 jam pertama dikali **2x**; jam ke-9 dikali **3x**; jam ke-10 s.d. ke-12 dikali **4x**.
    * **Hari Libur Nasional Jatuh pada Hari Kerja Terpendek (Sistem 6 Hari Kerja):** 5 jam pertama dikali **2x**; jam ke-6 dikali **3x**; jam ke-7 s.d. ke-9 dikali **4x**.
  * Perusahaan juga dapat memilih skema *Custom Multiplier* atau *Flat Rate* per jam.

---

### MODUL 3: Employee Self-Service (ESS) & Fasilitas Finansial

#### ESS-01: Self-Service Data Update
* Karyawan dapat mengajukan pembaruan alamat, nomor telepon, kontak darurat, status pernikahan/PTKP, dan nomor rekening bank melalui aplikasi. Perubahan masuk ke antrean *HR Approval* sebelum memperbarui tabel induk.

#### ESS-02: Multi-Tier Approval Workflow Engine
* Mesin alur persetujuan dinamis yang dapat dikonfigurasi per modul (`TIME_OFF`, `OVERTIME`, `ATTENDANCE_CORRECTION`, `REIMBURSEMENT`, `CASH_ADVANCE`).
* Mendukung persetujuan berjenjang (Level 1: *Direct Manager*, Level 2: *Department Head*, Level 3: *HR Admin*), aturan *auto-approve* jika atasan tidak merespons dalam $X$ hari kerja, dan delegasi persetujuan saat atasan sedang cuti.

#### ESS-03: Reimbursement (Klaim Pengeluaran)
* Karyawan mengunggah foto kuitansi/struk dengan nominal, tanggal transaksi, dan kategori (Medis, Transportasi, Perjalanan Dinas, Komunikasi).
* Sistem memvalidasi sisa plafon (*benefit balance*) berdasarkan level jabatan dan periode (bulanan/tahunan). Klaim yang disetujui masuk ke `payroll_sync_variables` sebagai komponen penambah gaji tidak kena pajak/sesuai aturan.

#### ESS-04: Cash Advance (Kasbon Karyawan)
* Karyawan mengajukan pinjaman tunai dengan memilih nominal dan tenor cicilan (1 s.d. 12 bulan).
* Setelah disetujui HR dan Finance, sistem otomatis membuat jadwal potongan cicilan pada tabel `cash_advance_installments` yang memotong gaji bulanan secara otomatis.

#### ESS-05: Earned Wage Access (EWA - Integrasi Mekari Flex)
* Menghitung porsi gaji yang sudah menjadi hak karyawan berdasarkan jumlah hari kehadiran aktual berjalan dalam satu bulan. Penarikan dana EWA dicatat sebagai potongan otomatis saat tutup buku penggajian.

#### ESS-06: Payslip & Tax Document Portal (1721-A1)
* Karyawan dapat melihat dan mengunduh slip gaji bulanan dalam format PDF terproteksi kata sandi (default: tanggal lahir `DDMMYYYY` atau 6 digit terakhir NIK) serta formulir bukti potong PPh 21 tahunan (1721-A1).

#### ESS-07: Company Announcement & Internal Polling
* Publikasi pengumuman perusahaan dengan filter target (Seluruh Perusahaan, Cabang tertentu, atau Departemen tertentu), dilengkapi pelacakan siapa saja yang sudah membaca (*read receipt*) dan fitur jajak pendapat (*polling*).

---

### MODUL 4: Talent Acquisition & Onboarding (ATS)

#### ATS-01: Career Page & Job Requisition
* Pembuatan permintaan kebutuhan tenaga kerja (*Job Requisition*) oleh manajer, persetujuan HR, dan publikasi otomatis ke *Career Page* perusahaan (sub-domain/embed) serta distribusi ke portal lowongan kerja.

#### ATS-02: Applicant Tracking System (Kanban Pipeline)
* Pengelolaan kandidat dalam papan visual *Kanban* (`Applied` -> `Screening` -> `HR Interview` -> `User Interview` -> `Technical Test` -> `Offering` -> `Hired` / `Rejected`).
* Menyimpan riwayat catatan wawancara, skor penilaian kandidat, dan bank data CV (*Talent Pool*) untuk pencarian kandidat di masa depan.

#### ATS-03: Automated Pre-Boarding & Onboarding
* Saat kandidat dipindahkan ke tahap `Hired`, sistem otomatis membuat draf profil karyawan di Modul Core HR, mengirimkan tautan pengisian data mandiri ke kandidat, serta mendistribusikan *onboarding checklist* kepada tim HR, IT (pembuatan email & penyiapan laptop), dan GA (kartu akses).

---

### MODUL 5: Performance Management (Manajemen Kinerja)

#### PM-01: KPI & OKR Management
* Penyusunan target kerja individu dan tim berbasis *Key Performance Indicators* (dengan bobot persentase per item, total wajib 100%) dan *Objectives and Key Results* (*Key Results* terukur dalam persentase atau angka).
* Mendukung rumus pencapaian: *Maximize* (semakin tinggi semakin baik), *Minimize* (semakin rendah semakin baik, misal tingkat komplain), dan *Binary* (0% atau 100%).

#### PM-02: 360-Degree Competency Appraisal
* Evaluasi perilaku/kompetensi multi-penilai yang mencakup *Self-Assessment*, *Manager Review*, *Peer Review* (rekan sejawat), dan *Subordinate Review* (bawahan), dengan bobot penilaian yang dapat dikustomisasi per hubungan penilai dan opsi anonimitas komentar.

#### PM-03: Continuous Feedback & 1-on-1 Meetings
* Ruang kolaborasi rutin antara manajer dan bawahan untuk mencatat agenda pertemuan berkala, poin diskusi, kesepakatan tindak lanjut (*action items*), serta pemberian apresiasi publik (*kudos*).

#### PM-04: Performance Calibration & 9-Box Talent Matrix
* Pemetaan otomatis hasil skor akhir kinerja (Sumbu X: *Performance*) dan skor kompetensi/potensi (Sumbu Y: *Potential*) ke dalam **9-Box Grid** (misal: *Star, High Potential, Core Player, Underperformer*).
* Menyediakan antarmuka kalibrasi bagi komite manajemen untuk menyelaraskan distribusi nilai antar-departemen sebelum penentuan bonus atau promosi.

---

### MODUL 6: Learning Management System (LMS)

#### LMS-01: Course & Content Builder
* Pembuatan modul pelatihan terstruktur (Kursus -> Bab -> Materi) yang mendukung video MP4, dokumen PDF, presentasi, dan tautan eksternal, dengan penugasan otomatis berdasarkan departemen, cabang, atau jenjang jabatan (misal: kursus wajib orientasi karyawan baru).

#### LMS-02: Quiz Assessment & Auto-Certification
* Pembuatan kuis evaluasi dengan bank soal pilihan ganda/benar-salah, batas waktu pengerjaan, dan batas nilai kelulusan (*passing score*). Karyawan yang lulus otomatis mendapatkan sertifikat PDF dengan nomor seri unik.

#### LMS-03: Learning Progress Analytics
* Dasbor pemantauan tingkat penyelesaian kursus (*completion rate*), rata-rata nilai ujian, dan durasi belajar per karyawan maupun per divisi.

---

### MODUL 7 & 8: HR Analytics, Compliance & Integrasi Ekosistem

#### AN-01: Executive HR Dashboard
* Visualisasi grafik *real-time* untuk metrik strategis: Total *Headcount*, *Turnover Rate* (sukarela vs. tidak sukarela), demografi (usia, gender, generasi, masa kerja), tingkat keterlambatan bulanan, dan tren jam/biaya lembur antar-cabang.

#### AN-02: Granular RBAC & Immutable Audit Trail (UU PDP)
* Pengaturan hak akses hingga level tindakan (`View`, `Create`, `Edit`, `Approve`, `Export`) dan lingkup data (`All Branches`, `Specific Branch`, `Own Department`).
* Setiap perubahan data karyawan, persetujuan cuti/lembur, dan ekspor data dicatat dalam tabel `audit_logs` yang bersifat *append-only* (tidak dapat diubah/dihapus) demi kepatuhan UU PDP dan audit ISO 27001.

#### AN-03: Custom Report Builder
* Pembuat laporan fleksibel di mana HR dapat memilih kolom dari berbagai modul (Core HR, Attendance, Time Off, Performance), menerapkan filter dinamis, menyimpan *template* laporan, dan mengekspornya ke format `.xlsx` atau `.pdf`.

#### INT-01: Native Payroll & PPh 21 Sync Bridge
* Pada tanggal *cut-off* penggajian (misal tanggal 25 setiap bulan), sistem mengunci data pada tabel `payroll_sync_variables` yang berisi rekapitulasi hari kerja aktual, menit keterlambatan, hari *unpaid leave*, total jam pengali lembur, *reimbursement* disetujui, cicilan kasbon, serta faktor prorata perubahan status/gaji.

#### INT-02: Open API & Webhook Ecosystem
* Menyediakan RESTful API terstandarisasi (autentikasi OAuth 2.0 / Bearer Token) dan *Webhook Event Dispatcher* (`employee.hired`, `employee.terminated`, `attendance.clocked_in`, `timeoff.approved`, `payroll.cutoff_locked`) untuk integrasi dengan sistem akuntansi (Mekari Jurnal), ERP (SAP, Oracle, NetSuite), maupun aplikasi internal perusahaan.

---

## 3. Kebutuhan Non-Fungsional (Non-Functional Requirements)

1. **Keamanan & Privasi Data (UU PDP Indonesia):**
   * Enkripsi in-transit menggunakan **TLS 1.3** dan enkripsi at-rest menggunakan **AES-256** untuk seluruh data identitas sensitif (NIK, NPWP, Rekening Bank, Slip Gaji).
   * Dukungan *Single Sign-On* (SSO) berbasis SAML 2.0 / OAuth 2.0 (Google Workspace, Microsoft Entra ID).
2. **Arsitektur Multi-Tenant & Multi-Entity:**
   * Setiap baris data pada tabel transaksi wajib memiliki indeks `company_id` untuk isolasi mutlak antar-perusahaan dalam satu klaster basis data.
3. **Performa & Penanganan Lonjakan Trafik (*Peak Load*):**
   * Mampu memproses hingga **10.000 permintaan absensi per detik** pada jam sibuk pagi (07:30–09:00 WIB) dan sore (17:00–18:30 WIB) dengan waktu respons API P95 **< 400ms**.
4. **Ketahanan Offline Mobile (*Offline-First Resilience*):**
   * Aplikasi mobile menyimpan paket absensi (koordinat GPS, *timestamp* terenkripsi dari server NTP, dan foto terkompresi) di penyimpanan lokal aman jika perangkat berada di area tanpa sinyal (*blank spot*), dan otomatis melakukan sinkronisasi saat koneksi kembali.

---

## 4. Arsitektur Canonical dan Batas Integrasi SSO-AUTH

Bagian ini menyatukan keputusan teknis yang sebelumnya tersebar di design spec, ADR, dan dokumen operasi.

### 4.1 Source of truth dan batas kepemilikan

- **SSO-AUTH** adalah sumber kebenaran untuk identity, `sub`, email terverifikasi, tenant registry, membership, status tenant, status aplikasi, app access, provisioning database, dan lifecycle session.
- HRMS tidak memiliki registrasi, password, reset password, atau tenant provisioning lokal. Login menggunakan `sso-sas` melalui callback `/auth/sso-sas/callback`, logout melalui package, backchannel logout `/api/sso-sas/backchannel-logout`, dan event receiver `/api/sso-sas/events`.
- `Tenant.public_id` UUID SSO-AUTH adalah tenant identity canonical. Tabel `tenants` HRMS hanya mirror lokal untuk metadata yang diperlukan aplikasi; `sso_tenant_id` harus unik dan tidak boleh diganti oleh slug atau nama tenant.
- `company_id`, `branch_id`, dan `site_id` bukan pengganti tenant ID. **Kondisi SSO-AUTH saat ini:** platform punya `companies` (`code`, `name`) dan `branches` (`name`) untuk console, ber-ID angka lokal, tanpa ID publik, dan **tidak dibuka lewat userinfo maupun API**; `site` belum ada sama sekali. HRMS belum boleh menyimpan referensi ke ketiganya sampai SSO-AUTH menyediakan ID publik dan API/event-nya. HRMS tidak membuat registry `companies` kedua.
- Data kepegawaian tetap terpisah dari identity. `employees.user_id` boleh kosong agar karyawan hasil import dapat ada sebelum akun SSO dibuat. Linking otomatis hanya boleh memakai email yang sudah `email_verified`; unlink atau account deletion tidak menghapus histori HR.

### 4.2 Alur login, workspace, dan authorization

1. `/login` mengarahkan ke SSO-AUTH melalui authorization code + PKCE yang disediakan `sso-sas`. Access token SSO bersifat **opaque** (bukan JWT) dan berlaku 15 menit; klaim didapat dari `GET /api/oauth/userinfo`. Hanya ID token, logout token, dan security event token yang bertanda tangan RS256.
2. `Authenticate` dan `Verify::<User>` memverifikasi session/grant. Grant disimpan pada cache bersama yang dapat dibaca oleh seluruh web/worker process, bukan memory lokal.
3. HRMS memilih tenant aktif dari `Sso::tenants()`, bukan dari URL, header, query, atau body request. Satu tenant dapat dipilih otomatis; lebih dari satu tenant memakai halaman workspace dengan POST yang divalidasi.
4. `Workspace` hanya membuka tenant yang masih diizinkan SSO-AUTH. Tenant suspended, aplikasi dinonaktifkan, account suspended/deleted, atau membership dicabut harus menyebabkan akses ditolak dan session/revocation diproses sesuai event/TTL.
5. SSO app access hanya menjawab “siapa boleh membuka HRMS”. Permission operasional tetap milik HRMS: employee CRUD, import/export, attendance, leave, approval, payroll, report, dan sensitive export.
6. `Owner`/`Admin` platform tidak otomatis menjadi superuser operasional HRMS. Admin aplikasi minimal mendapat `permissions.manage`; permission lain tetap eksplisit dan dibatasi tenant/data scope.

Permission baseline HRMS: `employees.view`, `employees.create`, `employees.update`, `employees.delete`, `employees.import`, `employees.export`, `employees.invite` (beri, kirim ulang, dan cabut akses; awalnya hanya admin aplikasi HRMS), `permissions.manage`, `self.view`, `self.update`. Role default per tenant: `employee` (self-service), `hr_officer` (view/create/update/import/export), dan `hr_manager` (employee operations). Role `employee` hanya diberikan sekali ketika membership HRMS pertama kali dibuat; pencabutan tidak boleh diam-diam menghidupkan kembali akses. Permission cache memakai namespace tenant.

### 4.3 Database-per-tenant

Platform SSO-AUTH adalah satu-satunya provisioner. Worker provisioning berjalan saat tenant dibuat atau HRMS diaktifkan, bukan saat halaman HTTP pertama dibuka.

| Area | Keputusan canonical |
|---|---|
| Database | Satu PostgreSQL database per tenant, dengan schema aplikasi `hrms`; database core/platform berada pada tenant database yang sama tetapi schema dan role berbeda. |
| Nama database | `TENANCY_PREFIX` + `_tenant_` + UUID tenant tanpa tanda hubung; dibentuk hanya dari UUID SSO-AUTH, bukan slug/nama/request. Maksimum PostgreSQL 63 karakter. |
| Role runtime | Role per tenant dan per aplikasi, misalnya `<prefix>_t<uuid_hex>_hrms`; role runtime tidak boleh membuat database/role atau mengakses schema aplikasi lain. |
| Password | Saat ini satu `TENANCY_SHARED_PASSWORD` untuk role runtime; ini risiko residual, bukan isolasi credential penuh. Production wajib secret manager, host PostgreSQL khusus, TLS `verify-full`, `scram-sha-256`, `pg_hba.conf` terbatas, dan rotasi. |
| Identity marker | `tenancy.tenant_identity` (kolom `tenant_id`, satu baris, dibuat platform) wajib berisi UUID tenant. Koneksi ditolak jika marker hilang, berbeda, atau database hasil restore salah tenant. |
| Defence in depth | Database isolation, schema/role isolation, `tenant_id` pada tabel domain, runtime tenant context, deny-by-default permission, dan audit. |
| Connection pool | Pool tenant maksimum 3, minimum 0, idle timeout 60 detik; budget koneksi harus dihitung terhadap `max_connections` sebelum production. |

HRMS mengunci central connection untuk `users`, tenant mirror, session, cache, cache lock, queue, dan framework tables. Model domain memakai koneksi tenant yang dibungkus `tenancy::run`/`scoped`; tidak ada koneksi tenant global yang dapat berubah antar-request. Task lokal, spawned task, lazy shared props, dan background job wajib menerima tenant context secara eksplisit.

Tidak ada transaksi lintas database dan tidak ada foreign key lintas database. Operasi lintas pusat/tenant harus idempotent: tenant visit, account linking, permission grant, app-access revoke, account deletion, import, export, dan event handling. Jika satu tenant gagal, login atau operasi tenant lain tidak boleh ikut gagal; job diulang melalui queue dan dead-letter/reconciliation.

### 4.4 Provisioning dan lifecycle tenant

Status tenant: `requested`, `provisioning`, `active`, `failed`, `suspended`. Status aplikasi per tenant: `provisioning`, `active`, `failed`, `disabled`, dengan dependency DAG.

Urutan worker:

1. lock provisioning per UUID;
2. membuat database/owner role dan mencabut `CONNECT` dari `PUBLIC`;
3. memeriksa/menulis `tenant_identity`;
4. membuat schema dan migrasi `core`;
5. membuat schema/migrasi setiap aplikasi aktif, termasuk `hrms`;
6. membuat runtime role, privilege, dan mengatur `LOGIN`/`NOLOGIN` sesuai status;
7. menjalankan smoke test koneksi dan menandai tenant aktif.

Provisioning gagal tidak menghapus hasil sebelumnya. Retry melanjutkan dari langkah yang belum selesai. Tenant yang belum siap dijawab `503` dengan pesan aman, bukan fallback ke database lain. Adopsi database lama hanya boleh dilakukan jika database tercatat pada registry, dimiliki owner yang benar, dan isinya diverifikasi.

### 4.5 Migrasi, data movement, dan compatibility

- Migrasi platform berada di `SSO-AUTH/database/migrations`, migrasi central HRMS di `HRMS/database/migrations`, dan migrasi tenant HRMS di `HRMS/database/tenant`. Ketiganya berkas `.rs` format bawaan Laravel for Rust (schema builder). Migrasi tenant dikompilasi ke dalam SSO-AUTH (`laravel::db::migrations!`), sehingga berkas baru baru berlaku setelah SSO-AUTH dibangun ulang lalu `tenants:migrate` dijalankan.
- Migrasi tenant bersifat additive/forward-only, satu file satu transaksi, `lock_timeout` 10 detik, dicatat migrator bawaan framework di tabel `migrations` tiap skema (`core.migrations`, `hrms.migrations`; role runtime hanya boleh membacanya). Tidak ada checksum: file yang telah diterapkan tidak boleh diubah, dan perubahan seperti itu tidak terdeteksi maupun dijalankan ulang. Selain itu tidak ada `down` atau `migrate:fresh` untuk tenant.
- `tenants:migrate` mendukung semua tenant atau satu tenant; gagal satu tenant menghasilkan exit code non-zero tetapi tidak menghentikan tenant lain. Belum ada perintah `tenants:status`; status dipantau di console/panel superadmin.
- Migrasi pemindahan data pusat menolak berjalan jika tabel HR pusat masih berisi data. Bila data lama ditemukan, backup, kelompokkan per tenant, salin dan verifikasi jumlah/sequence, lalu kosongkan central HR dengan persetujuan eksplisit. Role/permission perlu diberikan ulang setelah pemindahan.
- `laravel-tenancy-rust` 0.2 tidak dipakai karena incompatible dengan `laravel-rust` 0.1.x dan model password/registry SSO-AUTH. Adapter internal memakai API framework yang tersedia. Evaluasi ulang hanya setelah kedua platform naik ke versi yang kompatibel dan package menerima registry/password dari caller.

### 4.6 Akses login karyawan melalui SSO-AUTH (tahap 2)

Karyawan masuk ke HRMS dengan akun SSO. Tidak ada login kedua, dan HRMS tidak membuat password. SSO-AUTH sudah menyediakan API-nya (kontrak lengkap: `SSO-AUTH/docs/sso-integration.md`, bagian "API akses aplikasi").

#### Yang disediakan SSO-AUTH

| Hal | Perilaku |
|---|---|
| Autentikasi | HTTP Basic `client_id`:`client_secret` milik client yang terikat ke aplikasi `hrms`. Kode aplikasi diambil dari client, bukan dari isi permintaan. |
| Syarat tenant | Aktif, aplikasi HRMS aktif, langganan tidak lewat, dan saklar "Izinkan HRMS mengelola akses karyawan" menyala (bawaan: mati). |
| Beri | `POST /api/tenants/{tenant}/app-access` `{ actor_token, people: [{ email, name }] }`, 1–100 orang. `actor_token` = access token SSO orang yang menekan tombol, terbit untuk client ini; orang itu anggota aktif (bukan Karyawan) yang punya akses HRMS. |
| Hasil beri | `{ results: [{ email, status, sub?, message? }] }`, `status` = `invited`, `active` (+`sub`), `refused`, atau `limited`. |
| Cabut | `POST /api/tenants/{tenant}/app-access/revocations` `{ sub \| email, actor? }` → `{ revoked }`. `sub` didahulukan. `actor` hanya untuk catatan. |
| Penolakan cabut | 422 `protected` bila sasarannya Pemilik, Admin, atau admin aplikasi: hanya bisa dicabut dari console. |
| Error lain | 401 `invalid_client`/`invalid_actor`; 403 `application_unavailable`/`not_enabled`/`actor_not_allowed`; 429 batas laju. |
| Batas | Beri 60 permintaan/menit/client; cabut 300/menit/client. Akses baru 500 **orang per tenant** per 24 jam, dan email undangan dibatasi jumlah yang sama (`APP_ACCESS_DAILY_LIMIT`). Email yang sama tidak diundang ulang dalam 10 menit. |
| Jejak | Tiap tindakan masuk audit tenant; Pemilik dan Admin menerima ringkasan email tiap jam. Operator membersihkan dengan `app-access:revoke <client_id> --since <waktu> [--dry-run]`. |

#### Rancangan sisi HRMS

**Email wajib.** Wajib di formulir dan impor, unik di antara karyawan satu tenant yang tidak Berhenti dan tidak dihapus. Data lama tidak diubah; daftar menandainya (**Lengkapi email** / **Email ganda**) dan aksesnya tidak bisa diberikan sebelum diperbaiki. Dijaga di validasi, bukan constraint database.

**Beri akses.** Izin `employees.invite`. Dari daftar (pilih beberapa, atau semua yang belum, paling banyak 500 sekali tekan) dan dari detail karyawan (beri, kirim ulang, cabut). HRMS memanggil API saat tombol ditekan, per 100 orang, dengan token sesi HR dari `sso_sas::access_token`. Token dan secret tidak pernah sampai ke browser. Karyawan Berhenti tidak bisa diberi akses. Permintaan beri akses hanya diterima SSO dari orang yang perannya di organisasi bukan Karyawan, jadi `employees.invite` tidak berlaku bagi peran itu walaupun diberikan. "Semua yang belum" dan "pilih semua" tidak pernah memulihkan akses yang sudah dicabut; itu hanya lewat memilih orangnya. Undang ulang yang gagal tidak mengubah status Diundang atau Dicabut; hanya pesannya yang dicatat.

| Status | Arti |
|---|---|
| Belum diberi akses | Belum pernah diminta |
| Diundang | SSO menerima permintaan, orangnya belum pernah masuk HRMS |
| Aktif | Akun sudah tertaut ke data karyawan |
| Gagal | Ditolak atau tidak terkirim, dengan alasannya |
| Mencabut | Pencabutan belum berhasil, dicoba lagi otomatis; bisa ditekan lagi |
| Gagal dicabut | Pencabutan tidak berhasil; orangnya mungkin masih bisa masuk |
| Dicabut | Akses sudah dicabut |

HRMS tahu seseorang aktif saat ia pertama masuk dan akunnya tertaut lewat email terverifikasi; tidak ada panggilan balik dari SSO. Perubahan akses yang dibuat langsung di console tidak mengubah status ini.

**Pencabutan dan perubahan.**

- Status menjadi Berhenti atau karyawan dihapus: pencabutan diantrekan (job di queue pusat, membawa tenant), juga untuk akses yang dulu diberikan lewat console. SSO-AUTH lalu mengirim `access-changed` yang menutup sesi HRMS berjalan.
- Maksud mencabut ditulis dalam transaksi yang sama dengan perubahan datanya, baru diantrekan setelah tersimpan. Antrean yang menolak membuat statusnya Gagal dicabut.
- Karyawan yang sudah dihapus tidak punya halaman: daftar karyawan menampilkan yang aksesnya belum tercabut, dengan tombol **Cabut lagi**.
- Akun atau email yang juga dipakai karyawan lain yang masih bekerja (dipekerjakan lagi, email meja yang dioper) tidak dicabut.
- Ditolak `protected`: status Gagal dicabut dengan pesan untuk mencabut di console.
- Berhenti kembali Aktif: akses tidak kembali sendiri.
- Email diubah sebelum aktif: undangan lama dicabut, status kembali Belum diberi akses.
- Email diubah setelah aktif: data karyawan berubah, email login tetap (ditulis di formulir).

**Data dan operasi.** Status disimpan di tabel tenant `employee_access` (`database/tenant/…_create_permission_tables.rs` dan `…_create_employee_access_table.rs`); tenant yang sudah ada perlu `tenants:migrate` di SSO-AUTH. HRMS butuh queue worker. Konfigurasi memakai `SSO_SAS_URL`, `SSO_SAS_CLIENT_ID`, dan secret yang sudah ada.

#### Risiko yang tetap ada

- Refresh token membuat "token pelaku 15 menit" bisa diperbarui: penguasa server HRMS bisa bertindak atas nama siapa pun yang memakai HRMS dalam 30 hari terakhir, sebatas kuota, di tenant yang menyalakan saklar.
- Pencabutan cukup dengan client secret. Dibatasi saklar, batas laju, dan pemberitahuan; bisa dipulihkan dengan Beri akses lagi.
- Pemulihan saat insiden: `sso:rotate-secret <client_id> --revoke-old`, penangguhan client, lalu `app-access:revoke`.

### 4.7 Security model dan residual risks

Lapisan proteksi: SSO tenant membership, server-derived TenantContext, task-local scoped connection yang gagal-tertutup, database/schema/role isolation, tenant identity marker, `tenant_id` second layer, HRMS RBAC, field masking, export approval, append-only audit, queue isolation, dan event revocation.

Risiko yang harus dinyatakan kepada operator:

1. shared runtime password memungkinkan pemegang password dan UUID tenant lain mencoba masuk tenant lain;
2. proses HRMS yang diambil alih berpotensi memakai password tersebut untuk semua tenant;
3. PostgreSQL server bersama atau `PUBLIC CONNECT` dapat membuka database proyek lain bila privilege tidak diaudit;
4. `pg_hba.conf=trust` membuat pengujian password tidak bermakna;
5. pemeriksaan `tenant_identity` terjadi saat koneksi baru, sehingga koneksi harus diputus setelah restore/swap database;
6. server log, dump, `.env`, image, queue, dan Inertia props tidak boleh memuat secret.

Production controls: PostgreSQL khusus, private network, `hostssl`, SCRAM, TLS certificate verification, secret manager, `TENANCY_SHARED_PASSWORD` minimum 24 karakter, debug/log masking, `tenants:audit-privileges`, monitoring login role tenant, dan rotasi terjadwal maupun incident-driven.

### 4.8 Backup, restore, dan password rotation

- Backup central HRMS dan setiap tenant dilakukan terpisah; backup tenant tidak boleh memuat secret runtime.
- Restore selalu ke database baru. Verifikasi `tenant_identity`, owner, schema, role, isi tabel `migrations`, row counts, dan privilege sebelum cutover.
- PostgreSQL tidak boleh diganti ke database pulih hanya dengan mengubah config live; putuskan pool lama, jalankan smoke test scoped tenant, lalu cutover melalui maintenance/runbook yang memiliki rollback.
- Failover/restore belum dianggap selesai sampai berhasil diuji dengan RPO/RTO yang disepakati.
- Rotasi shared password: maintenance mode → buat secret baru → ubah platform dan HRMS → jalankan rotasi role platform → hentikan session lama → restart web/worker/scheduler → audit privilege → matikan maintenance mode. Jangan mengirim password dalam SQL.

### 4.9 Deployment dan operasional

Urutan deploy: SSO-AUTH migration/provisioner/worker, verifikasi app activation dan tenant provisioning, lalu HRMS migration/web/worker/scheduler. Queue worker wajib aktif karena provisioning, account lifecycle, app-access revoke, integration delivery, dan audit reconciliation bergantung padanya.

Checklist release: environment secret valid, `TENANCY_PREFIX` sama, SSL/SCRAM aktif, admin URL hanya worker, `max_connections` cukup, folder tenant migration terpasang, backup berhasil, smoke test tenant, `tenants:audit-privileges`, monitoring, incident contact, support SLA, dan rollback plan. First release memerlukan PostgreSQL khusus, staging, adoption sign-off, dan backup sebelum migration.

### 4.10 UI/UX dan stack

- Stack runtime: Laravel for Rust 0.1.x, Rust, Inertia, Vue 3, TypeScript, Tailwind 4, shadcn-vue, Vite, PostgreSQL. `sso-sas` adalah path dependency ke SSO-AUTH.
- Compatibility baseline: `laravel-rust` 0.1.x, Rust 1.99+, framework package yang sama dengan SSO-AUTH, dan `spatie-laravel-permission` dengan teams aktif. ID team local `i64` dipetakan ke `sso_tenant_id` UUID melalui mirror, bukan mengganti UUID platform.
- Sesi/cache/queue tetap central; UI tidak pernah menyimpan salinan data sensitif setelah logout. Menu boleh disembunyikan berdasarkan permission, tetapi server selalu memeriksa.
- Shell mengikuti pola SSO-AUTH: top bar, tenant switcher, theme light/dark, sidebar responsive, user menu, breadcrumbs, command/search affordance, alert/toast, dialog, table, pagination, form field, skeleton/loading, empty state, error page, dan accessible focus state.
- Halaman minimum: Welcome/Login, Workspaces, Dashboard, Employees index/show/create/edit, import/create/result, export, People/permission, Profile, 403, 404. Modul berikutnya menambah attendance, leave, overtime, payroll, ATS, performance, LMS, report, dan support.
- Mobile-first task path: clock-in/out, leave request, overtime approval, attendance correction, notification, payslip, dan profile update. UI harus toleran koneksi buruk, menunjukkan state pending/sync/error, dan tidak menganggap client timestamp sebagai kebenaran tunggal.
- Quality gates: UI tidak bergantung pada `app_role`, form server validation, no-store untuk authenticated pages, responsive at 390/768/1024/1440px, keyboard/accessibility checks, screenshot/visual review, dan loading/error states.

### 4.11 Delivery plan dan acceptance status

Urutan delivery canonical:

| Phase | Isi |
|---|---|
| P0 | Stack, SSO callback/logout/events, central schema, tenant mirror, workspace, permission model, audit, tenant connection guard, source-of-truth API. |
| P1 | Employee CRUD, verified-email linking, self-service, import/export all-or-nothing, sensitive field protection, tenant isolation tests, Vue shell. |
| P2 | Employee app-access invite/revoke, contracts/documents/e-sign, organization/effective-dated history, attendance, roster, leave, overtime, approvals, notifications. |
| P3 | Payroll cutoff/bridge, reimbursement, cash advance, payslip/tax portal, ATS/onboarding, performance, LMS, analytics, report builder, webhooks. |
| P4 | Offline/mobile hardening, anomaly detection, EWA, advanced integrations, load/DR/observability and optimization. |

Implementation tasks that must remain traceable: project boot and package compatibility; central/tenant migrations; SSO account sync and account-deleted handling; workspace/tenant scoped queries; RBAC/audit; CRUD; employee linking; profile; People permission screen; export; import validation/template; Vue UI shell/components/pages; real SSO verification; tenant provisioning; app-access lifecycle; operational runbooks.

Operational command contract: `tenants:provision [<slug>]`, `tenants:activate <slug> <app>`, `tenants:adopt <slug>`, `tenants:migrate [<slug>]`, `tenants:suspend`, `tenants:resume`, `tenants:backup`, `tenants:restore`, `tenants:audit-privileges`, dan `tenants:rotate-shared-password` dijalankan oleh platform/worker yang berwenang, bukan web runtime HRMS. HRMS central memakai migration command biasa; tenant migration dikelola provisioner berdasarkan `TENANCY_APP_MIGRATIONS`.

MVP implementation constraints yang tetap berlaku sampai capability penggantinya selesai: departemen/jabatan boleh berupa teks bebas, delete employee adalah soft delete, import maksimum 5.000 baris/5 MB all-or-nothing, export CSV/XLSX mengikuti filter aktif dan formula injection diamankan, belum ada SSR, email notification penuh, multi-bahasa, atau tenant background job yang dapat mengandalkan inherited task-local context. Semua constraint harus memiliki backlog exit criterion sebelum dipromosikan menjadi target production.

As-of 2026-12-10 baseline: platform tests 268/268 and HRMS tests 236/236 passed with PostgreSQL/SCRAM test setup; formatting and clippy were clean. Test coverage included runtime-role/database isolation, `SET ROLE`/admin denial, schema separation, same-ID tenant isolation, missing/mismatched marker, request tenant tampering, app permission isolation, suspended tenant/session close, concurrent scoped work, context recovery after error/cancel, Inertia prop isolation, RBAC, export isolation, provisioning retry/concurrency, migration safety, pool eviction/reconnect, password rotation, restore marker, secret scanning, and the shared-password boundary. Frontend TypeScript was not run, real SSO post-login page was not manually verified, tenant jobs/cache were not fully tested, restore cutover/failover and load testing were not completed, CI/monitoring were incomplete, and production readiness remained **NO_GO**. This status is evidence, not an acceptance claim.

Go-live requires: signed Q1–Q100 discovery records; tenant/company ownership decision; API/security contract; backup restore rehearsal; staging real SSO; tenant isolation and app-access tests; migration rehearsal; load/RPO/RTO evidence; support/SLA runbook; feature priority sign-off; and 3-month success metrics for admin hours, self-service, approval lead time, data errors, payroll rework, adoption, and support tickets.

### 4.12 Domain-modular implementation architecture

Implementasi backend dan frontend wajib dikelompokkan berdasarkan domain, bukan hanya berdasarkan tipe file.

Backend target:

```text
src/domains/{domain}/
├── delivery/http/       # route handler, request/response DTO
├── application/         # service/use case, command orchestration
├── domain/              # entity, value object, policy, repository port
├── infrastructure/      # PostgreSQL repository, mapper, provider adapter
└── tests/
```

Handler hanya melakukan authentication/context, parsing, memanggil service, dan response mapping. Service mengatur business use case, transaction, permission intent, audit, outbox, dan idempotency. Repository menangani persistence/query dan tidak boleh dipanggil langsung oleh handler. Domain tidak boleh bergantung pada HTTP, Inertia, Vue, SSO client, atau database driver.

Frontend target:

```text
resources/js/domains/{domain}/
├── pages/
├── components/
├── composables/
├── api/
├── types/
└── schemas/
```

`resources/js/shared` hanya berisi layout, auth/tenant context, UI primitives, generic feedback, generic API/error helpers, dan utility. `EmployeeTable`, employee types, employee composables, dan employee API tidak boleh tetap berada di global shared. Domain tidak boleh mengimpor implementasi domain lain secara langsung; komunikasi lintas domain memakai public contract/event.

Struktur, dependency rules, mapping dari folder runtime saat ini, roadmap ekstraksi, dan quality gates lengkap berada di [Domain-Modular Architecture](../04_Architecture/Domain_Modular_Architecture.md). Semua task dossier wajib memakai contract tersebut.
