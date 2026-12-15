# Task 003 — Organisasi dan Siklus Hidup Karyawan

**Status:** `PARTIAL_RUNTIME`  
**Fase:** P1/P2  
**Owner:** HR Organization Development  
**Dependensi:** 001, 002

## Architecture placement

- Backend owner: `src/domains/organization` dengan repository port untuk org graph, effective history, dan policy.
- Frontend owner: `resources/js/domains/organization/{pages,components,composables,api,types}`.
- Employee service hanya memakai public organization contract; tidak mengakses repository organization langsung.

## Fondasi

- Struktur organisasi memakai effective-dated graph; primary manager dan matrix/dotted-line manager dapat berbeda.
- Company/branch/site ownership mengikuti platform/core; department, position, grade, employment policy, dan reporting edge dapat dikelola HRMS sesuai keputusan tenant.
- Perubahan organisasi tidak menimpa histori dan tidak boleh membuat approval cycle.

## Masterdata

- Company/branch/site reference, department tree, job position/level, employment type, work location.
- Primary/matrix manager edges, effective date, end date, reason.
- Employment contract, probation, PKWT/PKWTT, promotion, mutation, demotion, termination/resignation.
- Approval route snapshot dan payroll impact marker.

## Logika bisnis

1. Setiap perubahan memiliki `effective_date`, `reason`, actor, evidence, dan approval.
2. Tidak boleh ada circular manager graph atau orphan approval route.
3. Mutasi/manager change yang berlaku tengah payroll period menandai prorata dan snapshot route baru hanya untuk request setelah effective date.
4. PKWT/probation memiliki reminder H-90/H-60/H-30/H-7/H-1 dan keputusan renewal/termination.
5. Resign/termination menjalankan offboarding checklist, asset return, final payroll flag, app-access revoke, dan data retention.

## Integrasi & pelaporan

- Employee update memakai `PATCH /employees/{employee_id}` dengan effective date dan event `employee.updated.v1`.
- Approval engine membaca organization graph yang berlaku pada tanggal request.
- Integrasi payroll menerima movement/prorata event; SSO menerima app-access revoke, bukan perubahan identity global.
- Reports: org chart, span of control, vacancy/headcount, movement timeline, contract expiry, probation due, manager matrix, approval route exception.

## Goals penerapan

- Perubahan employee/mutasi terbaca pada approval route sesuai SLA yang disepakati.
- Tidak ada approval yang hilang karena atasan cuti atau struktur berubah.
- Semua kontrak PKWT/probation kritis memiliki owner dan reminder.
- Histori legal dan payroll dapat diaudit tanpa overwrite.

## Dokumentasi penggunaan

### HR

1. Kelola department/position sesuai scope.
2. Buat movement request dengan dokumen dan tanggal efektif.
3. Simulasikan approval route dan payroll impact.
4. Publish setelah approval; review org chart dan reminder queue.

### Manager

- Tinjau team graph, primary/matrix assignment, dan delegasi approval sebelum perubahan berlaku.

### Troubleshooting

- Approval route kosong: cek manager edge efektif, membership, permission, dan cycle validation.
- Data lama berubah: gunakan movement/correction event, bukan update histori langsung.
- PKWT terlewat: cek reminder scheduler dan contract expiry report.


## Status di HRMS (2026-12-14)

Lima logika bisnis di atas sudah ada di runtime, kecuali yang tercatat di "Belum ada".

### Struktur dan garis atasan

- Departemen (bertingkat) dan jabatan (dengan level dan jumlah formasi) di halaman Organisasi. Perusahaan dan cabang dibaca dari platform dan hanya dipilih di sini.
- Atasan utama dan atasan matrix bertanggal efektif, dengan alasan. Garis baru menunggu persetujuan orang kedua; yang membuat siklus ditolak. Garis yang mulai selain hari pertama periode payroll (sehari sesudah cut-off, atau tanggal 1) ditandai prorata.
- Delegasi persetujuan bertanggal, diberikan HR atau atasan itu sendiri (halaman Tim saya).
- Rute persetujuan: dua tingkat atasan utama yang berlaku pada tanggalnya; delegasi aktif menggantikan; rute yang putus dilaporkan.
- Laporan: bagan atasan per tanggal, rentang kendali, formasi dan yang terisi, riwayat perubahan kerja, atasan matrix, dan rute bermasalah.

### Perubahan kerja

- Jenisnya penempatan, perpanjangan, pengangkatan tetap, promosi, mutasi, demosi, pemberhentian, pengunduran diri, dan koreksi; dengan departemen, jabatan, cabang, atasan, tanggal berlaku, alasan, dan dokumen.
- Selalu diajukan dulu. Orang lain dengan `employees.update` menyetujui atau menolaknya; pengaju dan orang yang bersangkutan tidak bisa. Kesepakatan pertama seseorang dari form karyawan baru, import, atau API langsung berlaku.
- Saat disetujui: rute persetujuan saat itu disimpan, event `hrms.employee.movement.v1` membawa tanggal dan tanda prorata, dan diterapkan pada tanggalnya (`employment:apply`).
- Membatalkan yang sudah disetujui menarik kembali garis atasan yang dibuatnya dan mengirim event yang sama dengan `cancelled: true`.
- Tanggal keluar berlaku walau ada perubahan lain bertanggal lebih jauh yang sudah masuk. Kesepakatan terakhir tetap tampil setelah orangnya keluar.
- Setelah pengajuan pernah ada (ditolak sekalipun), perubahan lewat import atau API tetap butuh persetujuan orang kedua.
- Bila tenant sudah punya departemen atau jabatan, form, import, dan API tidak bisa mengganti departemen/jabatan yang sudah terisi atau memberhentikan; hanya lewat perubahan kerja.

### Pemberitahuan dan API

- Saat perubahan kerja atau garis atasan diajukan (dari halaman, import, atau API), semua pemegang `employees.update` di tenant itu mendapat pemberitahuan di lonceng, kecuali pengaju dan orang yang bersangkutan. Pemberitahuannya ditandai terbaca untuk semua orang begitu pengajuan disetujui, ditolak, atau dibatalkan. Belum lewat email.
- `POST /api/v1/hrms/employees/{employee}/employment-changes` mengajukan perubahan kerja, dan `POST /api/v1/hrms/organization/reporting-lines` mengusulkan atasan. Keduanya memerlukan `employees.update` dan `Idempotency-Key`, dan tetap menunggu orang kedua. Kontraknya di `docs/03_API_Specifications/openapi_hrms_core.yaml`.

### Matriks permission

| Tindakan | Permission | Batasan tambahan |
|---|---|---|
| Lihat struktur, bagan atasan, laporan organisasi | `employees.view` | |
| Tambah, ubah, arsipkan departemen dan jabatan | `employees.update` | |
| Usulkan garis atasan, akhiri garis matrix (usul juga lewat API) | `employees.update` | |
| Setujui atau tolak garis atasan | `employees.update` | Bukan pengaju, bukan orang yang bersangkutan |
| Beri atau cabut delegasi siapa pun | `employees.update` | |
| Beri atau cabut delegasi sendiri | `self.view` | Hanya untuk dirinya sebagai atasan |
| Halaman Tim saya | `self.view` | Hanya timnya sendiri |
| Lihat riwayat hubungan kerja di data karyawan | `employees.view` | |
| Ajukan atau batalkan perubahan kerja (ajukan juga lewat API) | `employees.update` | |
| Lihat halaman Persetujuan dan memutuskan | `employees.update` | Bukan pengaju, bukan orang yang bersangkutan |
| Centang penyelesaian keluar | `employees.update` | |

Dari peran bawaan, `hr_officer` dan `hr_manager` memegang `employees.view` dan `employees.update`; `employee` memegang `self.view`.

### Kontrak, percobaan, dan keluar

- `hr:remind` mengingatkan akhir kontrak, percobaan, dan magang pada H-90, 60, 30, 14, 7, dan 1. Selain pemegang `employees.update` (dan `permissions.manage` mulai H-7), atasan utama yang punya akun menerima bagian bawahannya.
- Halaman Laporan menampilkan penanggung jawab tiap kontrak, apakah sudah diputuskan, dan tombol Perpanjang atau Akhiri.
- Karyawan yang keluar punya daftar "Penyelesaian keluar": aset, akses aplikasi, dan bawahan tercentang dari data; gaji terakhir, serah terima, dan masa simpan data dicentang HR dengan nama dan waktunya. Pemberhentian yang diterapkan mencabut akses aplikasi.

### Operator

- Jalankan `cargo run -- tenants:migrate [SLUG]` dari `SSO-AUTH` (setelah dibangun ulang) untuk migration `2026_12_14_140000` sampai `2026_12_14_180000`. Perintah yang sama memberi HRMS hak baca `core.companies` dan `core.branches`. Sebelum itu organisasi menjawab `503`.
- Pengingat dan perubahan bertanggal mendatang memerlukan `schedule:work` dan `queue:work`.

### Rollback dan kompensasi

- **Data tidak dihapus untuk membatalkan.** Perubahan yang belum diterapkan dibatalkan (garis atasan yang dibuatnya ditarik); yang sudah diterapkan dikoreksi dengan perubahan kerja jenis koreksi. Garis atasan diganti dengan garis baru, delegasi dicabut, departemen dan jabatan diarsipkan.
- **Migration hanya maju.** `2026_12_14_140000` sampai `180000` tidak punya `down`; semuanya tabel baru atau kolom baru yang boleh kosong atau punya nilai bawaan. Perbaikan skema ditulis sebagai migration baru.
- **Kembali ke versi HRMS sebelum Task 003:** putuskan atau batalkan dulu semua pengajuan yang menunggu. Versi lama tidak mengenal persetujuan, sehingga akan menerapkan pengajuan yang menunggu pada tanggalnya, dan catatan yang ditulisnya dianggap sudah disetujui. Jalur ini belum diuji.

### Bukti penerimaan

- `src/domains/organization/tests/`: struktur, garis atasan, laporan, pemberitahuan, API, dan isolasi antar-tenant.
- `src/domains/employees/tests/`: `movement_tests.rs`, `movement_api_tests.rs`, `approval_notice_tests.rs`, `offboarding_tests.rs`, `reminder_tests.rs`, `structure_edit_tests.rs`.
- `resources/js/domains/organization/pages/pages.test.ts` dan `resources/js/domains/employees/pages/pages.test.ts`: state kosong, proses, error, dan tanpa izin.

### Belum ada

- Pemberitahuan lewat email kepada penyetuju; yang ada hanya lonceng.
- Simulasi dampak payroll per perubahan kerja: perubahan hanya membawa tanda prorata dan efek gaji; simulasi periode ada di Payroll (Task 007).
- Memutuskan, membatalkan, atau membaca pengajuan lewat API; keputusan tetap di halaman Persetujuan.

### Perbaikan hasil audit (2026-12-14)

- "Site", work location, employment policy, dan grade diputuskan di [rancangan cuti, lembur, persetujuan, dan payroll](../../superpowers/specs/2026-12-14-cuti-lembur-persetujuan-payroll-design.md) (K1–K5); cuti dan lembur memakai mesin persetujuan Task 006.
- Tanggal keluar hanya diambil dari perubahan yang benar-benar mengeluarkan orangnya.
- Pencatat tidak bisa membatalkan sendiri pemberhentian atau pengunduran diri yang sudah disetujui.
- Penanda prorata mengikuti tanggal cut-off payroll (port `PayCalendar`).

## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [x] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [x] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [x] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [x] Tes isolasi antar-tenant untuk data organisasi.
- [x] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key (tidak ada job baru).
- [x] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [x] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [x] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
