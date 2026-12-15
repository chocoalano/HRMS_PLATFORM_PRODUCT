# Penuntasan Task 006 — ESS, persetujuan, dan notifikasi

Keputusan produk untuk sisa Task 006, dengan Mekari Talenta sebagai acuan. Ditetapkan tanpa
menunggu jawaban pemilik produk, sesuai instruksinya; yang keliru tinggal dikoreksi.

## Urutan

Tiap bagian selesai dengan tes, halaman web, API dan layar mobile bila dipakai karyawan, serta
migrasi tenant baru. Berkas migrasi yang sudah dijalankan tidak diubah.

## 1. Perubahan data pribadi (maker-checker)

- Telepon dan alamat tetap bisa diubah sendiri (risiko rendah).
- Lewat pengajuan: nama lengkap, tanggal lahir, jenis kelamin, NIK, NPWP, nomor BPJS, status
  PTKP, dan rekening. Email tidak bisa diajukan karena dipakai untuk masuk.
- Bukti (PDF/JPG/PNG, paling besar 5 MB) wajib untuk nama, NIK, NPWP, PTKP, dan rekening.
- Satu pengajuan menunggu per orang. Bisa dibatalkan selama menunggu.
- Diputuskan oleh pemegang `employees.sensitive`, bukan pemohon sendiri. Menolak wajib beralasan.
- Disetujui berarti langsung berlaku lewat use case yang sama dengan perubahan oleh HR.
- Nilai yang diajukan disimpan terenkripsi. Berada di domain `employees`, seperti persetujuan
  perubahan kerja; mesin persetujuan cuti/lembur tidak dipakai karena tidak ada atasan di alurnya.

## 2. Batas waktu persetujuan

- Aturan per jenis (cuti, lembur): jumlah tingkat, batas jam per giliran (kosong = tanpa batas),
  dan tindakan saat lewat: `escalate` (bawaan, HR diberi tahu dan bisa memutuskan) atau
  `approve` (setuju otomatis, hanya bila HR memilihnya).
- Setiap penyimpanan aturan menaikkan versi. Pengajuan menyimpan versi dan batas waktunya, jadi
  perubahan aturan tidak mengubah yang sedang berjalan.
- Pengingat ke pemberi persetujuan di separuh waktu. Perintah terjadwal tiap jam.
- Pemberi persetujuan yang akunnya dinonaktifkan diperlakukan seperti tidak punya akun: giliran
  jatuh ke HR.

## 3. Pengumuman

- Polling: satu pertanyaan, 2–6 pilihan, satu suara per orang dan boleh diganti. Hasil terlihat
  HR dan orang yang sudah memilih. Pilihan tidak bisa diubah setelah terbit.
- Lampiran: satu berkas PDF/JPG/PNG, paling besar 5 MB.
- Jadwal terbit: draf bisa diberi waktu; diterbitkan oleh perintah terjadwal.

## 4. Notifikasi

- Email sebagai saluran kedua, dikirim lewat antrean dengan coba ulang. Satu kiriman per
  notifikasi dan saluran, jadi tidak ada duplikat.
- Status kiriman: antre, terkirim, gagal, ditahan. HR melihat yang gagal dan mengirim ulang.
- Tiap orang bisa mematikan email. HR mengatur jenis apa yang diemailkan serta salam penutupnya.
- Push belum dibuat: perlu proyek dan kunci FCM/APNs.

## 5. Laporan

Umur pengajuan yang menunggu, antrean per pemberi persetujuan, keputusan lewat delegasi, alasan
penolakan, pengajuan tanpa penanggung jawab, waktu keputusan per versi aturan, serta tingkat
terkirim dan dibaca notifikasi.

## Di luar lingkup

Kepala departemen sebagai pemberi persetujuan (struktur departemen belum punya kepala; atasan
pada garis pelaporan yang dipakai), dan API pengaturan HR (aplikasi mobile hanya untuk layanan
mandiri).
