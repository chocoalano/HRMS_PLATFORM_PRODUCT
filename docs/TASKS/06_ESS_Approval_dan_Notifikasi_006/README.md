# Task 006 — Employee Self-Service, Approval, dan Notifikasi

**Status:** `IMPLEMENTED_EXCEPT_PUSH` — lihat "Belum dipenuhi"  
**Fase:** P1/P2  
**Owner:** HR Product + Workflow  
**Dependensi:** 001–005

## Yang sudah ada di runtime (2026-12-15)

- Mesin persetujuan (`src/domains/approvals`) untuk cuti dan lembur: satu atau dua tingkat atasan per jenis, HR mengambil alih bila tidak ada atasan yang bisa memutuskan, penolakan wajib beralasan, pengaju tidak bisa memutuskan sendiri. Kotak persetujuan di `/approvals` dan lonceng notifikasi.
- Koreksi absen, tukar shift, perubahan kerja, dan garis atasan diputuskan di alurnya masing-masing.
- Delegasi: atasan yang berhalangan digantikan lewat delegasi di modul organisasi (berjangka waktu, teraudit); penerima delegasi bisa memutuskan dan ikut diingatkan.
- Urutan pemberi persetujuan ditetapkan saat pengajuan dibuat, jadi perubahan aturan tidak mengubah pengajuan yang sedang berjalan.
- Pengumuman (domain organization, halaman `/announcements`): HR menulis draf, menerbitkan ke seluruh perusahaan, satu cabang, atau satu departemen, mengubah, menarik, dan melihat siapa yang sudah membaca (izin `announcements.manage`, dimiliki Staf HR dan Manajer HR). Mengubah yang sudah terbit membuat versi baru dan memberi tahu penerima lagi. Read receipt mencatat versi dan waktu. Operator: jalankan `tenants:migrate` untuk `2026_12_14_380000`.
- Perubahan data pribadi (domain employees): karyawan mengajukan nama, tanggal lahir, jenis kelamin, NIK, NPWP, BPJS, PTKP, dan rekening di `/profile` atau aplikasi mobile, dengan bukti untuk data berisiko tinggi. Pemegang `employees.sensitive` memutuskan di `/profile-changes`; bukan pemohon sendiri, dan penolakan wajib beralasan. Nilai disimpan terenkripsi; membuka pengajuan dan bukti tercatat di log akses data rahasia. Operator: jalankan `tenants:migrate` untuk `2026_12_15_100000`.
- Batas waktu: HR mengatur per jenis (cuti, lembur) jumlah tingkat, jam per giliran, dan tindakan saat lewat: diteruskan ke HR (bawaan) atau setuju otomatis. Setiap simpan menjadi versi baru; pengajuan yang sedang berjalan memakai versi saat ia dibuat. Pemberi persetujuan diingatkan di separuh waktu; akun yang dinonaktifkan dilewati ke HR. Operator: `tenants:migrate` untuk `2026_12_15_200000` dan penjadwal (`schedule:work`) harus jalan.
- Pengumuman juga bisa memuat polling (2–6 pilihan, satu suara per orang dan bisa diganti), satu lampiran PDF/JPG/PNG sampai 5 MB, dan jadwal terbit. Operator: `tenants:migrate` untuk `2026_12_15_300000`.
- Email sebagai saluran kedua: tiap orang bisa mematikannya; pemegang `notifications.manage` mengatur jenis yang diemailkan dan salam penutup, melihat yang gagal, mengirim ulang, serta melihat angka terkirim dan dibaca. Satu kiriman per notifikasi, dicoba sampai 5 kali. Operator: `tenants:migrate` untuk `2026_12_15_400000`, `queue`/`schedule` jalan, dan `MAIL_MAILER=resend` atau `ses` di `.env` (bawaan `log`, tidak benar-benar terkirim). Framework belum punya transport SMTP.
- Laporan persetujuan (`/approval-reports`, izin `leave.manage` atau `overtime.manage`): umur yang menunggu, antrean per pemberi persetujuan, pengajuan tanpa penanggung jawab, keputusan lewat delegasi, alasan penolakan, dan waktu keputusan per versi aturan (90 hari).
- Pengajuan orang yang berhenti atau akunnya disuspend: cuti dan lembur untuk hari sejak ia berhenti, tukar shift, dan perubahan data pribadi ditutup tiap jam (`*:close-departed`) dan tidak bisa disetujui. Pengajuan untuk hari yang sudah lewat tetap diputuskan karena memengaruhi upah.
- Batas waktu antrean lain: koreksi absen, tukar shift, perubahan data pribadi, perubahan kerja, dan garis atasan bisa diberi jam di Kotak persetujuan. Pengingat di separuh waktu, "Lewat batas waktu" sesudahnya; tidak ada yang disetujui otomatis. Operator: `tenants:migrate` untuk `2026_12_15_500000` dan `schedule:work`.
- Penyetuju tambahan untuk cuti dan lembur: sesudah atasan, aturan bisa meminta kepala departemen, HR, lalu Finance (pemegang `payroll.manage`). Kepala departemen diisi di Struktur organisasi; gilirannya dilewati bila belum diisi, sudah menyetujui, atau ia pengajunya. Tanpa pemegang Finance, HR yang diberi tahu. HR tetap bisa memutuskan giliran mana pun. Operator: `tenants:migrate` untuk `2026_12_15_600000` dan `700000`.
- Kotak persetujuan (web dan mobile) menampilkan pemeriksaan saat diajukan (saldo, lampiran, jarak hari, rekan satu atasan yang cuti; jam lembur terhadap batas) dan riwayat giliran beserta catatannya. Pengajuan yang dibuat sebelum ini tidak punya pemeriksaan. Operator: `tenants:migrate` untuk `2026_12_15_800000`.
- Prioritas dan templat per jenis notifikasi: ditandai penting (label di web dan mobile, awalan `[Penting]` di email), judul dan pembuka email dengan `{judul}`, `{nama}`, `{perusahaan}`. Saklar email pribadi tetap dihormati. Operator: `tenants:migrate` untuk `2026_12_15_900000`.
- Beranda web punya aksi cepat untuk mengajukan cuti, lembur, koreksi absen, dan perubahan data.
- Di luar lingkup: API pengaturan HR (aplikasi mobile hanya untuk layanan mandiri).

## Siapa yang diberi tahu

Berlaku untuk lonceng dan email dari semua modul.

- Akun yang disuspend, dihapus, atau sudah dikeluarkan dari perusahaan tidak dikirimi email dan dilewati sebagai penyetuju; gilirannya pindah ke HR.
- HR yang dibatasi cabang ikut diberi tahu untuk karyawan di cabangnya saja, termasuk pengingat kontrak dan dokumen. Izin seluruh perusahaan (`permissions.manage`, `payroll.manage`, impor, ekspor, undang) tidak berlaku bagi mereka.
- Bila tidak ada yang bisa memutuskan, pemegang `permissions.manage` (termasuk admin aplikasi dari platform) diberi tahu dan diarahkan ke `/people`.
- Pemeriksaan batas waktu (`*:chase`) juga menyusulkan pemberitahuan ke penyetuju yang baru berhak (atasan baru, delegasi, izin baru), termasuk permintaan export data identitas lewat `employees:chase`. Pengingat hanya ke yang berhak saat itu.
- Pengaju diberi tahu hasilnya: cuti dan lembur (juga bila dibatalkan HR), perubahan kerja, dan garis atasan. Rekan tukar shift diberi tahu bila pertukaran batal.
- Pemberitahuan yang menunggu ditandai selesai begitu urusannya diputuskan atau ditarik.
- Pengingat ringkasan lewat email mengikuti saklar email pribadi.

Operator: jalankan `migrate` (database pusat) untuk `2026_12_15_000000_add_is_admin_to_tenant_users`. Status admin terisi saat orangnya membuka HRMS atau saat akunnya disinkronkan.

## Belum dipenuhi

- Push notification: perlu proyek Firebase (FCM) dan kunci APNs.

Keputusan produk ada di `docs/superpowers/specs/2026-12-15-task-006-penuntasan-design.md` dan `2026-12-15-task-006-sisa-design.md`.

## API untuk aplikasi mobile

- `/api/v1/hrms/attendance`, `/time-off`, `/overtime`, `/approvals`, `/notifications`, `/announcements` (termasuk polling dan lampiran), `/notification-preferences`, `/profile`, dan `/profile-changes`: layanan mandiri karyawan dan keputusan atasan, dengan aturan yang sama dengan web. Kontrak: `docs/03_API_Specifications/openapi_hrms_core.yaml`.
- Setiap `POST`, `PUT`, `DELETE` wajib `Idempotency-Key`; absen mendukung `offline`.
- `/notifications` memberi 20 per halaman beserta jumlah belum dibaca; `opens` menunjuk layar aplikasi yang menindaklanjuti (`approvals`, `attendance`, `announcements`, `profile`, atau kosong).
- Belum ada API: pengaturan HR.
- **Login di Flutter:** memakai client publik (PKCE, tanpa secret) `ESS Mobile` di SSO-AUTH dengan `app_code` HRMS. HRMS menerima token ber-`aud` client itu di API bila `SSO_MOBILE_CLIENT_ID` diisi (`.env.example`).
- Aplikasi Flutter ada di `ess_mobile/` (pola GetX): absen GPS dan selfie, riwayat, koreksi, tukar shift, cuti, lembur, persetujuan, notifikasi, pengumuman, dan profil dengan pengajuan perubahan data.

## Architecture placement

- Backend owner: `src/domains/approvals` dan `src/shared/notifications`; ESS commands tetap dimiliki domain asal.
- Frontend owner: `resources/js/domains/approvals` serta domain page masing-masing untuk submit request.
- Workflow engine tidak boleh menjadi generic repository atau mengambil alih business rule leave/overtime/payroll.

## Fondasi

- SSO app access menentukan entry; HRMS permission menentukan action.
- Approval workflow adalah versioned state machine dengan direct manager, department head, HR/Finance, delegation, escalation, dan SLA.
- Mobile approval tidak boleh melewati server authorization; reject wajib memiliki reason.
- Notification delivery idempotent, observable, memiliki retry, suppression, dan read receipt.

## Masterdata

- Workflow definition, step, approver resolver, delegation, escalation/SLA.
- ESS profile fields, field risk classification, change request, evidence.
- Notification template, channel, audience, priority, schedule, delivery/read state.
- Announcement, target scope, poll, response, policy version.

## Logika bisnis

1. Request snapshot mengambil organization/policy yang berlaku saat dibuat.
2. Approver unavailable memakai delegation dengan date range dan audit; tidak ada reassignment diam-diam.
3. SLA aging memicu reminder/escalation, tetapi auto-approve hanya jika policy eksplisit.
4. Self-service hanya mengubah field allowed; rekening/PTKP/high-risk change masuk maker-checker.
5. Announcement target branch/department/company; read receipt mencatat versi dan waktu, bukan bukti pemahaman.

## Integrasi & pelaporan

- Menggunakan command endpoint domain, approval instance, notification queue, dan outbox events.
- SSO account suspension/revocation menutup action pending yang tidak lagi berwenang.
- Reports: approval aging/bottleneck, delegated approvals, rejected reason, notification delivery/read rate, unhandled queue, policy change impact.
- API errors memakai `code`, `message`, field errors, dan `correlation_id`.

## Goals penerapan

- Pengajuan tidak lagi tertahan tanpa owner/SLA.
- Manager dapat approve/reject dari mobile dengan data yang cukup dan aman.
- Karyawan dapat mengurus perubahan data dasar tanpa tiket manual HR.
- Notification failure dapat dilihat dan di-retry tanpa duplikasi.

## Dokumentasi penggunaan

### Employee

1. Buka quick action, isi request, lampirkan evidence jika diminta.
2. Pantau status, next approver, komentar/reason, dan notification.

### Approver

1. Buka Approval Inbox.
2. Periksa scope, summary, evidence, policy result, dan audit context.
3. Approve/reject; jika tidak bertugas, atur delegation melalui jalur resmi.

### HR Admin

- Kelola workflow version, SLA, notification template, audience, dan exception queue.

### Troubleshooting

- Request macet: cek approver/delegation/SLA queue.
- Notifikasi tidak masuk: cek delivery provider, suppression, retry, dan inbox event.
- Field tidak dapat diubah: cek risk tier dan approval route.


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [ ] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [ ] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [ ] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [ ] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
