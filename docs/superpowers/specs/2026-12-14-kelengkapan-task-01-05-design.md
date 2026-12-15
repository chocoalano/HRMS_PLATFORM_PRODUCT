# Kelengkapan Task 01–05

**Tanggal:** 2026-12-14. **Status:** dikerjakan atas permintaan "lengkapi dulu bagian Belum dibangun, Menunggu pihak luar atau keputusan Anda, dan Backup berkas". Semua keputusan di bawah adalah keputusan product owner sementara dan boleh diubah.

## 1. Pembanding

Mekari Talenta, dari cuplikan hasil pencarian (pusat bantuannya menolak pembacaan otomatis):

- Absen disimpan di perangkat saat tanpa jaringan dan dikirim saat tersambung.
- Cuti yang dibawa ke tahun berikutnya dibatasi jumlahnya dan punya masa berlaku dalam bulan.
- Cuti bersama dipotong dari cuti tahunan oleh admin.
- Peran admin bisa dibatasi per cabang.

Undang-undang: UU 8/1997 menyimpan dokumen keuangan 10 tahun; UU 27/2022 tidak menetapkan angka dan membatasi penyimpanan pada tujuannya.

## 2. Keputusan

### Cuti

| # | Keputusan |
|---|---|
| C1 | Satuan simpan saldo dan pengajuan menjadi **setengah hari**. Setengah hari hanya untuk satu tanggal, paruh pertama atau kedua, dan hanya pada jenis yang mengizinkannya. |
| C2 | Jatah per jenis: manual (seperti sekarang), tahunan (`default_days` per tahun kalender, atau saat mulai memenuhi syarat), atau bulanan (`default_days`/12, dibulatkan ke setengah hari sehingga setahun tepat). |
| C3 | Sisa akhir tahun boleh dibawa paling banyak N hari (kosong = semua), dan yang dibawa hangus setelah akhir bulan M bila belum terpakai. Hari yang dibawa dipakai lebih dulu. |
| C4 | Setiap pergerakan punya tanggal berlaku; jatah dan hangus otomatis punya kunci periode sehingga tidak pernah dua kali. |
| C5 | Cuti bersama: HR memilih tanggal, nama, dan jenis cuti yang dipotong (boleh tidak memotong), serta siapa yang tetap masuk. Berlaku untuk semua karyawan aktif; yang memenuhi syarat dipotong walau saldonya jadi minus. Bukan hari libur resmi, jadi upah lembur tidak berubah. |
| C6 | Kalender tim: atasan, rekan satu atasan, dan bawahan. Rekan hanya melihat "Cuti", bukan jenisnya. HR melihat semuanya. |

### Absensi

| # | Keputusan |
|---|---|
| A1 | Offline: absen disimpan di browser dan dikirim saat tersambung, paling lama 72 jam. Jam yang dipakai jam perangkat, jam terima ikut disimpan, dan selalu menunggu tinjauan. |
| A2 | Tukar shift: karyawan memilih jadwalnya dan jadwal rekan satu departemen; rekan setuju dulu, lalu atasan atau pemegang `attendance.manage`. Hanya jadwal yang belum dimulai dan belum diabsen. |
| A3 | Mesin absensi: impor file log (PIN, waktu, masuk/pulang) dan API bertanda tangan untuk adapter mesin, dengan pemetaan PIN per karyawan. Protokol vendor tertentu belum dibuat karena tidak ada mesinnya. |

### Akses, laporan, retensi, operasi

| # | Keputusan |
|---|---|
| S1 | Pembatasan cabang diberikan per orang. Yang dibatasi melihat karyawan cabangnya, dirinya, dan bawahannya; pengaturan yang berlaku seluruh perusahaan tertutup baginya. |
| R1 | Laporan ditambah: cakupan jadwal dan perbandingan cabang (absensi); saldo dan cuti hangus, cuti terpakai per jenis, umur persetujuan (cuti); jam lembur per orang dan departemen, kerja melebihi shift tanpa pengajuan (lembur); masuk, keluar, dan turnover (karyawan). |
| T1 | Retensi: foto dan bukti absensi 90 hari (tetap). Data identitas dan dokumen mantan karyawan, serta ketukan absen lama, bisa dihapus setelah N tahun tetapi **bawaannya mati** dan hanya jalan sesudah HR menyalakannya; minimal 5 dan 2 tahun. Gaji dan audit tidak dihapus. |
| O1 | Berkas unggahan dicadangkan harian oleh `files:backup` (isinya sudah terenkripsi dengan `APP_KEY`) dan bisa dipulihkan ke folder baru. |
| O2 | Staging dan produksi: runbook dan daftar konfigurasi. Server dan akunnya disediakan pemilik. |

## 3. Tetap menunggu pihak luar

Liveness (perlu penyedia), tanda tangan elektronik tersertifikasi (perlu akun penyedia; port `SignatureProvider` sudah siap), server staging/produksi, dan uji dengan mesin absensi sungguhan.
