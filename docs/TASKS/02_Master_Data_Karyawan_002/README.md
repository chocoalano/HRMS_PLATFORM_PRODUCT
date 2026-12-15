# Task 002 — Master Data Karyawan

**Status:** `PARTIAL_RUNTIME`  
**Fase:** P1  
**Owner:** HR Operations  
**Dependensi:** 001

## Architecture placement

- Backend owner: `src/domains/employees/{delivery/http,application,domain,infrastructure,tests}`.
- Frontend owner: `resources/js/domains/employees/{pages,components,composables,api,types,schemas}`.
- `Employee`, import/export, linking, document metadata, dan employee permissions tidak boleh ditambah ke global `src/actions`, `src/models`, `resources/js/components`, atau `resources/js/types` setelah ekstraksi dimulai.

## Fondasi

- Employee master adalah sumber kebenaran HRMS untuk data kepegawaian, bukan identity global.
- Employee dapat ada sebelum akun SSO; `user_id/user_sub` boleh kosong.
- Email wajib dan unik di antara karyawan yang tidak Berhenti; akses login diberikan dan dicabut dari HRMS (izin `employees.invite`, PRD §4.6).
- Semua record tenant-scoped; company/branch/site hanya opaque reference ke platform/core jika bukan HRMS-owned.
- Sensitive fields NIK, NPWP, bank, BPJS, salary, dan dokumen memiliki classification, masking, retention, export grant, dan audit.

## Masterdata

- Employee: employee code, nama, email, phone, tanggal lahir, gender, join date, status, contract end, employment type.
- Employment history: status, position, salary effect, effective date, reason, legal document.
- Identity link: `sso_sub`, verified email, link/unlink state.
- Documents: KTP, NPWP, KK, contract, SP, passport/KITAS, expiry, signature state.
- Asset assignment: laptop, phone, vehicle, access card, serial, condition, handover/return.
- Import template, validation result, quarantine/error row, export definition.

## Logika bisnis

1. `employee_code` unik dalam scope tenant/company yang disepakati; NIK aktif tidak boleh duplikat.
2. Import maksimal 5.000 baris/5 MB, validasi seluruh file lebih dulu, satu baris gagal berarti tidak ada perubahan tersimpan.
3. Export mengikuti filter aktif, field allowlist, sensitive approval, watermark/expiry, dan formula-injection protection.
4. Linking otomatis hanya melalui email `email_verified=true`; linking manual membutuhkan permission dan audit.
5. Delete adalah soft delete/offboarding; histori legal/payroll/audit tidak dihapus.
6. Contract expiry dan document expiry menghasilkan reminder/escalation.

## Integrasi & pelaporan

- API: `GET/POST /employees`, `GET/PATCH/DELETE /employees/{employee_id}`, `/employees/imports`, `/employees/exports`.
- Event: `hrms.employee.created.v1`, `updated.v1`, `terminated.v1`; outbox/inbox dan correlation ID wajib.
- Integrasi dokumen/e-sign memakai provider adapter dan signed webhook, bukan direct database write.
- Reports: employee directory, missing document, contract expiry, headcount/status, sensitive access/export, import error, asset outstanding.
- Reconciliation: HR vs Finance vs branch source, duplicate employee, unlinked employee, stale document, failed e-sign.

## Goals penerapan

- HR dapat menemukan profil/dokumen sesuai scope tanpa spreadsheet manual.
- 100% perubahan master memiliki actor, effective date, reason, audit, dan histori.
- Import valid/invalid menghasilkan outcome deterministik dan dapat diulang aman.
- Export sensitive field hanya berhasil untuk permission/purpose yang benar.
- Error data lintas HR/Finance/branch memiliki queue owner dan SLA.

## Dokumentasi penggunaan

### HR Admin

1. Pilih workspace yang diberikan SSO.
2. Buka Employees, cari/filter sesuai scope.
3. Buat atau ubah employee dengan effective date dan reason.
4. Upload dokumen/asset, cek expiry, lalu submit approval jika required.
5. Gunakan template import; preview error; commit hanya setelah seluruh baris valid.
6. Buat export dengan purpose dan field minimum.

### Employee

- Buka profile sendiri; ubah hanya field self-service yang diizinkan.
- Lihat dokumen dan status link akun; jangan mengirim NIK/bank melalui chat.

### Troubleshooting

- Duplicate: periksa employee code/NIK aktif dan scope company.
- Employee belum muncul: cek tenant/workspace, soft-delete, atau import result.
- Tidak dapat export: minta explicit export grant dan purpose.
- Dokumen tidak dapat dibuka: cek classification, expiry, signature state, dan object storage reference.


## Status di HRMS (2026-12-14)

Cakupan task ini sudah ada di runtime, kecuali yang tercatat di "Belum ada". Status tetap `PARTIAL_RUNTIME`: tanda tangan elektronik masih simulasi.

### Data identitas dan pembayaran

- NIK (16 angka), NPWP, BPJS Kesehatan dan Ketenagakerjaan, status PTKP, dan rekening bank. Semuanya boleh kosong, walau PRD HR-01 mewajibkannya, karena data karyawan yang sudah ada belum memilikinya.
- Halaman karyawan menampilkannya tersamar (`3201********0004`). Nilai lengkap hanya untuk `employees.sensitive`, lewat halaman tersendiri yang setiap kali dibuka tercatat di audit.
- NIK tidak boleh sama di antara karyawan yang tidak Berhenti, termasuk saat seseorang diaktifkan kembali lewat form atau import.
- Import dan export karyawan tidak membawa data ini; hanya export data identitas yang membawanya.

Operator: jalankan `cargo run -- tenants:migrate [SLUG]` dari `SSO-AUTH` untuk `2026_12_13_100000_create_employee_identities_table.rs`. `APP_KEY` wajib dicadangkan; tanpanya data ini tidak bisa dibaca lagi. Pembatalan migration berarti migration baru yang menghapus tabel `employee_identities` beserta isinya.

### Data master

- Status Aktif, Tidak aktif, Berhenti, dan Mengundurkan diri; dua yang terakhir berarti sudah keluar.
- Setiap perubahan data karyawan tercatat di `employee_history` dengan nilai sebelum dan sesudah (terenkripsi), tanggal berlaku, alasan, sumber, dan pelaku. Ubah, hapus, dan identitas mewajibkan alasan; tanggal berlaku tidak boleh di masa depan.
- Inventaris aset (halaman Aset): kode unik dan status tersedia, dipegang, perbaikan, atau hilang.

### Status kerja dan kontrak

- Riwayat per karyawan: jenis hubungan kerja, jabatan, departemen, akhir kontrak, tanggal efektif, alasan, dan pencatatnya. Catatan hanya bertambah.
- Akhir kontrak wajib untuk kontrak, percobaan, dan magang; tidak boleh ada untuk karyawan tetap.
- Catatan bertanggal hari ini atau lampau langsung diterapkan. Yang bertanggal mendatang diterapkan `employment:apply` (00:10) dan sebelum itu boleh dibatalkan. Catatan lampau tidak menimpa jabatan dari catatan yang lebih baru.
- `hr:remind` (07:00) mengirim satu email ringkasan dan notifikasi lonceng ke setiap pemegang `employees.update` pada H-30, 14, 7, dan 1 sebelum kontrak atau dokumen berakhir, serta saat ulang tahun. Mulai H-7 diteruskan juga ke pemegang `permissions.manage`.

### Aset

- Serah terima laptop, telepon, kendaraan, kartu akses, dan lainnya beserta nomor seri dan kondisi; lalu pengembaliannya.
- Satu nomor seri tidak bisa sedang dipegang dua orang.
- Karyawan melihat asetnya di halaman profil. Karyawan yang Berhenti atau akan dihapus dengan aset belum kembali diberi peringatan.

### Dokumen digital

- KTP, NPWP, KK, kontrak, SP1–SP3, KITAS, dan paspor; PDF, JPG, atau PNG yang dikenali dari isinya, paling besar 5 MB, dengan tanggal kedaluwarsa bila ada.
- Isi berkas terenkripsi dengan `APP_KEY` di disk privat server, `storage/app/private/tenants/<uuid>/documents/`.
- Unggah, unduh, dan hapus hanya untuk `employees.sensitive`; karyawan boleh mengunduh miliknya sendiri. Ketiganya tercatat di audit. Hapus tidak menghilangkan berkas dari disk.

### Export, laporan, dan rekonsiliasi

- Export karyawan: pilih kolom dari daftar yang diizinkan, tulis keperluan, format XLSX, CSV, atau PDF. Tidak pernah membawa nomor identitas.
- Export NIK, NPWP, PTKP, BPJS, dan rekening memerlukan `employees.export` dan `employees.sensitive`, keperluan 10–200 karakter, dan persetujuan orang lain; berkasnya bisa diunduh peminta selama 24 jam dan diawali baris "RAHASIA".
- Halaman Laporan: kontrak yang berakhir dalam 90 hari atau sudah lewat, karyawan aktif tanpa KTP atau kontrak, dan aset yang masih dipegang karyawan yang sudah keluar.
- Halaman Akses data rahasia (`employees.sensitive`) dan riwayat impor beserta baris errornya.
- Halaman Rekonsiliasi: unggah daftar Finance atau cabang, selisihnya mendapat penanggung jawab dan tenggat tujuh hari; juga data ganda, karyawan tanpa akun, dokumen kedaluwarsa, dan dokumen yang belum ditandatangani.

### Templat dan tanda tangan dokumen

- Templat kontrak dan SP1–SP3 dengan isian `full_name`, `nik`, `job_title`, `start_date`, `end_date`. `base_salary` ditolak sampai payroll ada.
- Alurnya draf → dikirim (ditandatangani HR) → dibaca → ditandatangani atau ditolak karyawan. Salinan PDF masuk ke dokumen karyawan.
- **Penyedianya simulasi, bukan tanda tangan elektronik tersertifikasi.** Penyedia resmi dipasang sebagai adapter baru untuk port `SignatureProvider`.
- Webhook `POST /api/v1/hrms/integrations/webhooks/simulasi` bertanda tangan HMAC; tanpa `HRMS_ESIGN_WEBHOOK_SECRET` menjawab `404`.

### API bearer

- `/api/v1/hrms/employees` (daftar, profil, tambah, ubah, hapus), `/employees/imports`, `/employees/exports`, `/employees/{id}/app-access` dan `/app-access/revoke`, dengan `Idempotency-Key`, correlation id, dan bentuk error yang sama.
- Berbeda dari rancangan awal: id berupa angka, import dan export dijawab langsung (bukan job), dan hapus mewajibkan alasan. `openapi_hrms_core.yaml` sudah disesuaikan.

### Operator

- Jalankan `cargo run -- tenants:migrate [SLUG]` dari `SSO-AUTH` (setelah dibangun ulang) untuk migration `2026_12_13_100000` sampai `2026_12_14_130000`. Sebelum itu organisasi menjawab `503`.
- Folder `storage/app/private/tenants/` harus dicadangkan sendiri: `tenants:backup` hanya membawa database. Berkas dan `APP_KEY` harus sama-sama ada untuk bisa dibuka lagi.
- Pengingat dan perubahan bertanggal mendatang memerlukan `schedule:work` dan `queue:work`; email memerlukan pengaturan `MAIL_*` (`MAIL_MAILER=log` hanya menulis ke log).
- `HRMS_ESIGN_WEBHOOK_SECRET` (24 karakter atau lebih) hanya perlu bila webhook dipakai.

### Belum ada

- Tanda tangan elektronik tersertifikasi; menunggu akun penyedia.
- Persetujuan berjenjang untuk dokumen; yang butuh dua orang baru export data identitas.
- Unggah dokumen dan serah terima aset lewat API.
- Efek gaji pada riwayat kepegawaian hanya berupa tanda; gaji dicatat terpisah di Payroll (Task 007).

### Perbaikan hasil audit (2026-12-14)

- Halaman Akses data rahasia juga mencatat gaji yang dicatat, export payroll, lampiran cuti, selfie, dan bukti koreksi.
- Menghapus karyawan ditolak bila masih memegang aset atau punya perubahan kerja yang menunggu.
- Tautan akun yang dilepas HR tidak tersambung lagi sendiri saat orangnya masuk; menautkan manual tetap bisa.
- Penyimpanan yang bersamaan (form, API, import) tidak bisa lagi menghasilkan dua karyawan aktif dengan email yang sama.

## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [x] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [x] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [x] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [x] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya. Belum penuh: state pending dan error pada formulir yang baru terbuka setelah tombol ditekan (aset, templat) belum punya tes.
- [x] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [x] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
