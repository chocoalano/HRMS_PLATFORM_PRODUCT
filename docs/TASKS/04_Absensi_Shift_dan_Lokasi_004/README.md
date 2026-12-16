# Task 004 — Absensi, Shift, Roster, dan Lokasi

**Status:** `PARTIAL_RUNTIME`  
**Fase:** P2  
**Owner:** Operations + HR  
**Dependensi:** 001, 002, 003

## Architecture placement

- Backend owner: `src/domains/attendance` dan adapter device di `src/domains/integrations`.
- Frontend owner: `resources/js/domains/attendance/{pages,components,composables,api,types}`.
- Geofence/calculation policy berada di domain; GPS/device provider dan persistence berada di infrastructure.

## Fondasi

- Attendance engine memakai server time/receipt time sebagai authority dan menyimpan device timestamp sebagai evidence.
- Sumber absensi: mobile GPS/selfie, biometric machine, web, dan offline sync; client signal fake GPS bukan bukti tunggal.
- Site/geofence, timezone, shift, roster, tolerance, dan worker policy bersifat effective-dated dan scoped.
- Offline event harus signed, idempotent, tersimpan lokal aman, lalu direkonsiliasi ketika online.

## Masterdata

- Site coordinates, radius, timezone, allowed multi-site list, flexible-location policy.
- Shift template: start/end, overnight, break, tolerance, holiday/weekend rules.
- Employee schedule/roster, shift swap eligibility, device mapping, machine PIN.
- Raw punch, normalized attendance, GPS/selfie/device evidence, anomaly state, correction request.

## Logika bisnis

1. Haversine/geofence dan liveness/device checks menentukan evidence, lalu attendance status dihitung server.
2. Shift malam memakai logical work date; split shift memiliki segment terpisah.
3. Missing clock-out menghasilkan exception; tidak boleh otomatis ditandai mangkir tanpa policy/review.
4. Offline event memakai idempotency key/event ID, conflict resolution, grace period, dan audit.
5. Shift swap membutuhkan eligibility, mutual confirmation, manager approval, dan roster version lock.
6. Clock-in lewat tolerance memicu late rule; no clock-in setelah cutoff memicu notification/escalation.

## Integrasi & pelaporan

- API: `/attendance`, `clock-in`, `clock-out`, `corrections`, `approvals`, `punches`, `shift-swaps` (lihat OpenAPI).
- Device adapters memakai raw punch ingestion, mapping employee, retry, deduplication, dan reconciliation.
- Event: attendance clocked-in/out, exception, correction approved; outbox/inbox untuk payroll/notification.
- Reports: daily attendance, late/early, missing punch, geofence anomaly, device health, roster coverage, overtime source, branch/site comparison.
- Dashboard real-time menampilkan last event, unclocked after tolerance, sync backlog, dan exception aging.

## Goals penerapan

- Mengurangi rekap manual akhir bulan dan duplicate punch.
- Semua attendance memiliki source, server receipt, evidence state, policy version, dan audit.
- Offline sync tidak menggandakan atau menghilangkan event.
- Manager dapat menyusun roster 50+ karyawan dan menyetujui correction dari mobile.

## Dokumentasi penggunaan

### Employee

1. Buka Attendance, cek site/shift yang aktif.
2. Clock-in/out dengan camera/live evidence.
3. Jika offline, cek status `PENDING SYNC`; jangan submit berulang.
4. Ajukan correction dengan alasan dan evidence.

### Supervisor/HR

1. Review roster dan site assignment.
2. Tinjau exception, anomaly, missing punch, dan pending correction.
3. Setujui/reject correction dengan reason.
4. Reconcile device log sebelum payroll cutoff.

### Troubleshooting

- GPS di luar radius: cek allowed site/flexible policy, jangan ubah attendance langsung.
- Offline backlog: cek device event ID dan sync worker.
- Mesin tidak masuk: cek adapter credentials, machine mapping, timezone, dan raw punch queue.


## Status di HRMS (2026-12-14)

Yang dibangun adalah putaran 1 "Inti absensi". Rancangan: `docs/superpowers/specs/2026-12-14-task-004-absensi-design.md`.

### Sudah ada

- Lokasi absensi (koordinat, radius 10–5000 m, WIB/WITA/WIT) dan penugasannya per karyawan, bertanggal, dengan mode fleksibel.
- Template shift (termasuk lewat tengah malam), roster massal, split shift, libur, salin minggu. Mengisi hari yang sudah berjadwal menggantinya, kecuali dicentang sebagai shift kedua. Jadwal yang sudah diabsen tidak bisa diubah.
- Absen masuk/pulang dari browser dengan GPS dan selfie dari kamera. Jam server yang resmi. Di luar radius perlu alasan dan menunggu tinjauan; tanpa jadwal ditandai di luar jadwal.
- Koreksi sampai 31 hari ke belakang dengan bukti opsional; persetujuan memakai rute Task 003. Pada split shift, shiftnya dipilih. Jam pulang yang lebih awal dari jam masuk dibaca sebagai esok harinya bila selang kerjanya paling lama 18 jam. Ketukan asli tidak pernah diubah.
- Laporan harian, pengecualian beserta umurnya, anomali lokasi, rekap bulanan XLSX.
- Pengingat belum absen (30 menit setelah toleransi) dan penghapusan selfie setelah 90 hari.
- API atas nama pemilik token: jadwal dan riwayat, absen (termasuk offline), koreksi, tinjauan, dan tukar shift; event outbox untuk absen, koreksi disetujui, dan pengecualian.

### Belum ada

- Liveness; menunggu penyedia.
- Pengujian mesin dengan perangkat asli (penerima ADMS dan connector baru diuji dengan tiruan).
- Adapter merek di luar protokol push ZKTeco, dan sumber connector Access (`.mdb`) atau SQL Server.
- Mode kiosk dan pengenalan wajah.
- Peta untuk memilih koordinat.
- Mengunggah bukti koreksi lewat API (mengunduhnya sudah bisa).
- Dashboard real-time; yang ada ringkasan harian di halaman Laporan.

### Jaringan absen (2026-12-15)

Rancangan: [jaringan absensi](../../superpowers/specs/2026-12-15-jaringan-absensi-design.md).

- Absen dari browser dan aplikasi bisa dibatasi ke jaringan kantor: daftar IP/CIDR untuk seluruh perusahaan dan untuk tiap lokasi, dan daftar Wi-Fi (BSSID dan/atau nama) tiap lokasi. Yang diisi harus cocok. Di luar jaringan: minta alasan dan tinjau dulu (bawaan), atau tolak, dipilih per lokasi. Penugasan fleksibel dan absen offline tidak diperiksa; mesin dan impor log tidak terpengaruh.
- Aturan dijalankan di use case absen, bukan middleware HTTP, karena lokasi baru diketahui setelah posisi dinilai. Alamat klien mengikuti `TRUSTED_PROXIES`; `CLIENT_IP_HEADER` membaca header seperti `CF-Connecting-IP` hanya dari proksi tepercaya.
- API absen menerima `wifi_ssid` dan `wifi_bssid`; tiap absen menyimpan IP, Wi-Fi, dan hasilnya (cocok, tidak, atau tidak diperiksa). Aplikasi ESS mengirim Wi-Fi bila sistem mengizinkan.
- Operator: jalankan `tenants:migrate` untuk `2026_12_15_970000`.

### Kiosk dan verifikasi wajah (2026-12-15)

Rancangan: [kiosk dan verifikasi wajah](../../superpowers/specs/2026-12-15-kiosk-dan-verifikasi-wajah-design.md). Cara pasang di [runbook](../../05_Operations/Runbook_Staging_Produksi.md).

- Kiosk adalah tablet bersama di satu lokasi, dengan token sendiri (`hkd_...`, hanya hash yang disimpan, tampil sekali, bisa diganti). Karyawan menyebut PIN mesinnya atau menunjukkan QR dari aplikasi ESS (berlaku 60 detik), lalu fotonya diambil. Hanya karyawan yang ditugaskan ke lokasi kiosk yang diterima; arah masuk/pulang bisa ditentukan server.
- Pipeline absennya sama dengan absen web: jadwal, aturan jaringan (untuk IP kiosk; kiosk tidak bisa dimintai alasan, jadi absen di luar daftar menunggu tinjauan), idempotensi. Sumbernya `kiosk`, foto disimpan seperti selfie (hapus 90 hari).
- Pengenalan wajah lewat `trait BiometricVerificationProvider` di domain, dengan penyedia `none`, `stub` dan `http`. Kiosk "cocokkan wajah" menandai absen yang wajahnya tidak cocok, foto layar, tanpa wajah acuan, atau penyedia tidak tersedia untuk ditinjau; foto tanpa wajah ditolak. Wajah acuan didaftarkan HR dengan persetujuan karyawan dan disimpan terenkripsi.
- Tidak dibangun: layar kiosk, pencarian wajah 1:N, ONNX/pgvector, hapus acuan otomatis saat karyawan berhenti.
- Operator: `migrate` untuk `2026_12_15_020000` (pusat) dan `tenants:migrate` untuk `2026_12_15_980000`; atur `BIOMETRIC_PROVIDER` bila wajah dicocokkan.

### Kelengkapan (2026-12-14)

Tukar shift, absen offline, mesin absensi, pembatasan per cabang, laporan cakupan jadwal dan perbandingan cabang, serta retensi absen lama sudah ada di runtime. Keputusannya di [rancangan kelengkapan](../../superpowers/specs/2026-12-14-kelengkapan-task-01-05-design.md).

- Bukti koreksi yang sudah diputuskan dihapus setelah 90 hari, sama seperti selfie. Ketukan absen lama hanya dihapus bila HR memilih batasnya (paling sedikit 2 tahun) di Pengaturan absensi.
- Operator: jalankan `tenants:migrate` untuk `2026_12_14_340000` sampai `2026_12_14_370000`, dan `2026_12_15_950000` (profil pemetaan log).

### Impor log mesin (2026-12-15)

Rancangan: [impor log mesin](../../superpowers/specs/2026-12-15-impor-log-mesin-design.md).

- Berkas `.xlsx`, `.xls`, CSV, dan teks, paling besar 5 MB dan 20.000 baris, 62 hari ke belakang.
- Profil pemetaan kolom disimpan per tenant; bisa juga dipetakan saat unggah dengan pratinjau 10 baris.
- Masuk/pulang ditentukan dari jam bila berkas tidak pernah menyebut "pulang" atau profil memintanya: diurutkan menurut waktu, ketukan dalam 3 menit diabaikan, pertama masuk dan terakhir pulang, shift malam disambung.
- **Aturan tinjauan (berubah):** pasangan masuk–pulang dari mesin, termasuk kiriman API, diterima tanpa tinjauan walau di luar jadwal (tetap ditandai "di luar jadwal"). Ketukan tunggal menunggu tinjauan dan dilepas otomatis begitu pasangannya tiba. Masuk pada shift berjadwal tidak pernah menunggu; tanpa pulang ia menjadi "belum absen pulang". Absen dari browser dan aplikasi tidak berubah.
- `direction` pada API bertanda tangan boleh dikosongkan. Kiriman yang menyebutnya berperilaku seperti sebelumnya.

### Penerima ADMS dan connector lokal (2026-12-15)

Rancangan: [penerima ADMS dan connector](../../superpowers/specs/2026-12-15-penerima-adms-dan-connector-design.md). Cara pasang di [runbook](../../05_Operations/Runbook_Staging_Produksi.md).

- Mesin ber-push ZKTeco mengirim sendiri ke `/iclock`, diakui lewat nomor seri dan (opsional) jaringan asal.
- `crates/attendance-connector` membaca folder ekspor atau basis data SQLite/MySQL/PostgreSQL, menyangga di SQLite lokal, dan mengirim ke API bertanda tangan.
- **Aturan baru:** pemberitahuan tinjauan untuk absen masuk dari mesin tanpa jadwal (ADMS, connector, maupun unggahan) ditahan 18 jam, menunggu pasangan pulangnya.

### Matriks permission

| Kemampuan | `self.view` (punya data karyawan) | Atasan utama | `attendance.view` | `attendance.manage` | `attendance.approve` |
|---|---|---|---|---|---|
| Absen dan ajukan koreksi sendiri | Ya | Ya | — | — | — |
| Lihat laporan dan rekap | — (riwayat sendiri di Absensi saya) | Bawahan langsung | Semua | — | — |
| Susun roster | — | Bawahan langsung | — | Semua | — |
| Atur lokasi, penugasan, shift | — | — | — | Ya | — |
| Putuskan koreksi dan tinjauan | — | Sesuai rute (termasuk delegasi) | — | — | Semua, kecuali milik sendiri |

Peran awal: petugas HR mendapat `attendance.view` dan `attendance.manage`; manajer HR ketiganya. Peran awal hanya diberikan pada kunjungan pertama, jadi **orang yang sudah pernah masuk perlu diberi izin absensi lewat halaman Izin**.

### Operator

- Jalankan `cargo run -- tenants:migrate [SLUG]` dari `SSO-AUTH` (setelah dibangun ulang) untuk migration `2026_12_14_190000` sampai `2026_12_14_220000`. Sebelum itu aplikasi menjawab `503` untuk tenant tersebut.
- `schedule:work` menjalankan `attendance:alert` (tiap 15 menit) dan `attendance:purge-selfies` (01:00).
- Browser hanya memberi kamera dan GPS lewat HTTPS atau `localhost`.

### Troubleshooting

- "Belum ditugaskan ke lokasi": tugaskan lokasi di Pengaturan absensi.
- Di luar radius padahal di kantor: periksa koordinat dan radius lokasi; jangan ubah data absen.
- Penugasan lokasi yang dihentikan tidak menerima absen masuk lagi; yang sedang bekerja masih bisa absen pulang.
- Kamera atau lokasi tidak terbaca: izinkan di browser, dan pastikan alamatnya HTTPS.

### Perbaikan hasil audit (2026-12-14)

- Hari libur dan cuti yang disetujui tampil sebagai "Hari libur" atau "Cuti", bukan tidak hadir, dan tidak diingatkan.
- Absen di luar radius, di luar jadwal, berakurasi rendah, atau berlokasi tiruan menunggu tinjauan, dan yang berwenang diberi tahu.
- Menolak koreksi atau absen wajib memakai catatan; hasilnya diberitahukan ke pengaju dan karyawan.

## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [x] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [x] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [x] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [x] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key (tidak ada job antrean baru; dua perintah terjadwal berjalan per tenant).
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya. Belum penuh: halaman absensi belum punya tes komponen; yang diuji baru pengiriman absen (`useClock`).
- [x] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [x] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
