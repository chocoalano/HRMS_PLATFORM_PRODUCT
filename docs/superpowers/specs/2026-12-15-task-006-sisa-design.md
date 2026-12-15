# Task 006 — sisa isi dokumen task (selain push)

Disetujui pemilik produk: "kerjakan semua kecuali push". Keputusan rinci di bawah diambil dengan
Mekari Talenta sebagai acuan. Menyusul `2026-12-15-task-006-penuntasan-design.md`.

## 1. Menutup pengajuan orang yang tidak lagi berwenang

- Berlaku bila karyawan berstatus berhenti atau dihapus, atau akun tertautnya disuspend/dicabut.
- Pengajuan miliknya yang masih menunggu (cuti dan lembur untuk hari sejak ia berhenti, tukar shift,
  perubahan data) dibatalkan oleh sistem. Yang untuk hari yang sudah dijalani, termasuk koreksi absen,
  tetap diputuskan karena menyangkut upah.
  Teraudit tanpa aktor; saldo cuti yang tertahan kembali.
- Memutuskan pengajuan orang seperti itu ditolak saat itu juga; penyapuan berjalan tiap jam.
- Perubahan kerja dan garis atasan tidak ikut: itu pekerjaan HR, bukan pengajuan orangnya.

## 2. Batas waktu untuk persetujuan lain

- Koreksi absen, tukar shift, perubahan data pribadi, perubahan kerja, dan garis atasan punya batas
  jam sendiri (kosong = tanpa batas).
- Separuh waktu: pemberi persetujuan diingatkan. Lewat: diingatkan lagi sebagai "Lewat batas waktu".
  Tidak pernah setuju otomatis.
- Diatur di Kotak persetujuan oleh pemegang izin yang memutuskan jenis itu.

## 3. Pemberi persetujuan tambahan (cuti dan lembur)

- Urutan: atasan (1–2 tingkat), lalu bila dinyalakan: kepala departemen, HR, Finance.
- Kepala departemen ditetapkan di halaman Organisasi. Giliran dilewati bila tidak ada kepala, atau
  kepalanya si pengaju atau sudah menyetujui di giliran sebelumnya.
- Finance = pemegang izin payroll (`payroll.manage`); tidak ada peran baru.

## 4. Info untuk pemberi persetujuan

- Hasil pemeriksaan kebijakan disimpan saat pengajuan dibuat (saldo, lampiran, rekan setim yang
  cuti, jarak hari pengajuan; jam lembur terhadap batas).
- Riwayat: kapan diajukan, versi aturan, tiap giliran: siapa, kapan, catatan.
- Tampil di web dan mobile.

## 5. Templat dan prioritas notifikasi

- Per jenis: prioritas (biasa/penting) dan, opsional, judul serta pembuka email dengan
  `{judul}`, `{nama}`, `{perusahaan}`.
- Penting: ditandai di daftar notifikasi (web dan mobile) dan judul emailnya berawalan `[Penting]`.
  Pilihan orang untuk mematikan email tetap dihormati.

## 6. Aksi cepat di beranda web

Ajukan cuti, ajukan lembur, koreksi absen, ubah data pribadi — hanya untuk yang punya data karyawan.

## Di luar lingkup

Push (perlu FCM/APNs) dan API pengaturan HR.
