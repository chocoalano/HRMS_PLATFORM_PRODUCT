# Rancangan Task 004 putaran 1: Inti absensi

Sumber: `docs/TASKS/04_Absensi_Shift_dan_Lokasi_004/README.md`, PRD TA-01 dan TA-03. Tanggal: 2026-12-14.

## Tujuan

Karyawan absen masuk dan pulang dari browser dengan GPS dan selfie, server yang menentukan hasilnya, dan HR tidak perlu merekap manual di akhir bulan.

**Termasuk:** lokasi dan radius, template shift, roster, absen masuk/pulang (web dan API), koreksi dan tinjauan, laporan dan rekap bulanan, pengingat belum absen.

**Tidak termasuk (menyusul):** tukar shift, mesin absensi fisik, mode offline, liveness (butuh penyedia luar), kalender hari libur nasional, cuti (Task 005), perhitungan lembur (Task 005).

**Yang dianggap gagal:** jam absen bisa ditentukan dari perangkat; data absen asli bisa ditimpa; orang dinyatakan mangkir secara otomatis; kiriman ganda menghasilkan absen ganda.

## Pendekatan

| | Cara | Untung | Rugi |
|---|---|---|---|
| **A (dipilih)** | Setiap ketukan absen disimpan apa adanya dan tidak diubah. Hasil harian dihitung dari ketukan, roster, dan koreksi. | Riwayat utuh, shift terpisah dan lewat tengah malam alami, mesin absensi nanti tinggal menambah ketukan. | Perhitungan sedikit lebih banyak. |
| B | Satu baris per orang per hari yang diperbarui (seperti `schema_postgresql.sql`). | Sederhana. | Riwayat hilang saat koreksi, split shift janggal, data mesin sulit digabung. |

## Aturan

### Lokasi

- Lokasi absensi milik HRMS: nama, koordinat, radius 10–5000 m, zona waktu (WIB, WITA, WIT), boleh ditautkan ke cabang platform. Bisa diarsipkan.
- Karyawan diberi satu atau beberapa lokasi, berlaku sejak tanggal tertentu. Mode **fleksibel** melekat pada penugasan itu: koordinat dicatat tanpa membatasi radius.
- Absen dinilai terhadap lokasi terdekat di antara yang ditugaskan; zona waktunya dipakai. Tanpa penugasan lokasi, tidak bisa absen.
- Koordinat diisi dengan mengetik angka atau tombol "Pakai posisi saya sekarang". Tidak ada peta.

### Shift dan roster

- Template shift: kode, nama, jam mulai, jam selesai (selesai ≤ mulai berarti lewat tengah malam), menit istirahat, toleransi terlambat.
- Roster per karyawan per tanggal: satu shift, beberapa shift yang tidak tumpang tindih (split), atau libur.
- "Salin minggu sebelumnya" menyalin susunan shift; jamnya diambil dari pengaturan shift saat disalin, bukan jam minggu lalu. Shift yang diarsipkan dilewati, dan bila jam yang baru membuat jadwal bentrok, tidak ada yang disalin (diputuskan 2026-12-18).
- Disusun sekaligus untuk banyak orang: pilih orang, rentang tanggal, hari dalam minggu. Bisa menyalin minggu sebelumnya.
- Pemegang `attendance.manage` mengatur semua; atasan utama mengatur bawahan langsungnya.
- Jadwal yang sudah ada absennya tidak bisa diubah.
- Tanggal kerja adalah tanggal mulai shift, menurut zona waktu lokasi.

### Absen

- Hanya akun yang tertaut ke data karyawan yang masih bekerja.
- Jam resmi adalah jam server. Jam perangkat disimpan sebagai bukti saja.
- Wajib GPS dan selfie langsung dari kamera (tidak bisa memilih dari galeri).
- Di dalam radius: diterima. Di luar radius (bukan fleksibel): ditolak dengan jarak sebenarnya. Karyawan bisa mengirim ulang dengan alasan; hasilnya **menunggu tinjauan**.
- Masuk boleh mulai 2 jam sebelum shift sampai shift selesai. Pulang boleh sampai 6 jam setelah shift selesai.
- Tanpa jadwal hari itu: diterima, ditandai **di luar jadwal** untuk ditinjau.
- Pada split shift, masuk dicatat ke shift paling awal yang jendelanya terbuka dan belum diabsen; pulang menutup absen masuk yang masih terbuka.
- Ditandai anomali bila akurasi GPS lebih buruk dari 100 m atau klien API melaporkan lokasi palsu.
- Kiriman dengan kunci yang sama dicatat sekali. Masuk kedua sebelum pulang ditolak.

### Status harian

- Dihitung server: hadir, terlambat (lewat toleransi; menitnya dihitung dari jam mulai), pulang cepat, belum absen pulang, tanpa absen, libur, menunggu tinjauan.
- "Pulang cepat" berarti pulang sebelum shift selesai. "Tanpa absen" muncul setelah shift selesai; "belum absen pulang" setelah batas pulang lewat. Keduanya pengecualian untuk ditinjau, bukan mangkir.

### Koreksi dan tinjauan

- Karyawan mengajukan koreksi: tanggal, jam masuk dan/atau pulang, alasan, bukti berkas (opsional). Paling jauh 31 hari ke belakang, boleh untuk hari tanpa ketukan sama sekali.
- Disetujui atau ditolak oleh penyetuju tingkat pertama menurut rute Task 003 (termasuk delegasi) atau pemegang `attendance.approve`. Bila rutenya kosong, hanya pemegang izin. Tidak pernah oleh pengaju sendiri.
- Koreksi yang disetujui menjadi jam yang dipakai; ketukan asli tetap tersimpan.
- Antrean yang sama menampilkan absen di luar radius dan di luar jadwal.

### Laporan dan pengingat

- Absensi harian per tanggal, lokasi, dan departemen; terlambat dan pulang cepat; pengecualian beserta umurnya; anomali lokasi.
- Rekap bulanan per karyawan (hari hadir, menit terlambat, pengecualian), bisa diunduh XLSX.
- Beranda hari ini: sudah masuk, belum masuk setelah toleransi, menunggu tinjauan.
- Lewat 30 menit dari toleransi tanpa absen masuk: lonceng ke karyawan dan atasannya, sekali per shift.

### Akses, privasi, sistem lain

- Izin baru: `attendance.view` (lihat semua), `attendance.manage` (lokasi, shift, roster), `attendance.approve`. Atasan melihat bawahannya tanpa izin khusus.
- Selfie disimpan terenkripsi di disk privat, hanya dibuka oleh pemiliknya dan peninjau (tercatat di audit), dan **dihapus setelah 90 hari**. Data absennya tetap.
- API: `POST /api/v1/hrms/attendance/clock-in`, `/clock-out`, `/corrections`, atas nama pemilik token, dengan `Idempotency-Key`.
- Event: `hrms.attendance.clocked_in.v1`, `clocked_out.v1`, `correction_approved.v1`, `exception.v1`.

## Batasan teknis

- Arsitektur yang berlaku: domain `attendance`, hanya memakai akar domain `organization` (orang, atasan, rute).
- Tabel baru di `database/tenant/`; migrasi dijalankan ke tenant dev `pt-sinergi-abadi-sentosa` begitu dibuat, sebelum penjaga kesiapan mensyaratkannya.
- UI berbahasa Indonesia, hanya komponen shadcn-vue, dengan panduan di tiap halaman. Pratinjau kamera memakai elemen `video` karena itu tampilan, bukan kontrol.
- Browser hanya memberi kamera dan GPS lewat HTTPS atau `localhost`.

## Diserahkan ke pelaksana

Nama tabel dan modul, pembagian halaman, dan urutan pengerjaan.
