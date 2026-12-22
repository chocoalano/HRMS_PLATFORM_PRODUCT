# Keputusan produk setelah perburuan bug HRMS

Diputuskan pemilik produk, 18 Desember 2026. Sumber: bagian 4 [laporan perburuan bug](../../reviews/2026-12-17-laporan-bug-hunt.md). Rincian di bawah pilihan adalah turunan teknisnya.

## 1. Batas kasbon bersifat akumulasi

- Sisa pokok semua kasbon yang masih hidup (menunggu persetujuan, disetujui belum cair, sedang diangsur) ditambah pengajuan baru tidak boleh melewati batas.
- Diperiksa saat mengajukan **dan** saat menyetujui.
- Angka "bisa dipinjam" yang dilihat peminjam (web dan API) adalah sisa batas.
- Orang lain tidak diberi angka yang bisa dipakai menghitung gaji (perbaikan batch 1 #6 tetap berlaku).
- Batas jumlah kasbon aktif tetap berlaku seperti sekarang.
- Kasbon yang sudah ada dan melewati batas tidak diubah.

## 2. Peringatan target belum disetujui saat membuka penilaian

- Dialog konfirmasi "Buka penilaian" menyebut jumlah dan nama peserta yang targetnya belum disetujui (paling banyak 10 nama, lalu "dan N lainnya"), serta akibatnya: mereka tidak mendapat nilai akhir.
- Cara menghitung nilai tidak berubah. Penilaian tetap boleh dibuka.

## 3. Kursi lowongan terbuka lagi bila orang batal bergabung

- Berlaku bila karyawan hasil konversi yang masih **belum mulai** dihapus atau diberhentikan.
- Jumlah terisi lowongannya berkurang satu, sekali saja per konversi. Lowongan yang "Terpenuhi" kembali ke status sebelum terpenuhi.
- Lowongan yang sudah ditutup atau dibatalkan secara manual hanya dikurangi jumlahnya, tidak dibuka lagi.
- Riwayat lamaran dan konversi tetap ada; perubahannya tercatat di audit.
- Yang berhenti setelah mulai bekerja tetap terhitung.
- Batas: calon yang tidak datang diaktifkan otomatis pada tanggal mulainya, jadi mengakhirinya sesudah itu tidak membuka kursi dengan sendirinya. Celah ini ditutup dengan penanda dari HR: kotak centang "Tidak pernah masuk kerja" pada perubahan kepegawaian jenis pemutusan dan pengunduran diri. Penanda disimpan pada pengajuan (`employment_changes.never_started`), berlaku untuk karyawan berstatus apa pun, dan kursi dibuka tepat saat perubahan diterapkan, lewat jalur dan aturan yang sama (sekali per konversi, hanya konversi terbaru). Tanpa penanda sistem tidak menebak dari absensi atau tanggal. Pada jenis perubahan lain penanda diabaikan.
- Data lama tidak disesuaikan.

## 4. Karyawan belum mulai boleh mengajukan perubahan data, termasuk rekening

- Perilaku tidak berubah: setiap perubahan tetap disetujui HR.
- Dokumen arsitektur diperbarui: perubahan data pribadi adalah satu-satunya pengajuan yang boleh sebelum mulai.
- Satu tes mengunci keputusan ini.

## 5. Peserta yang belum selesai bisa dipindahkan ke versi kursus terbaru

- Pemegang izin kelola LMS menekan tombol di halaman kursus; dialog menyebut jumlah orang yang akan dipindahkan dan bahwa mereka mengulang dari awal pada versi baru.
- Yang dipindahkan: penugasan pada versi lama yang belum selesai dan belum dibatalkan, mengikuti batas cabang orang yang menekan.
- Yang sudah selesai dan sertifikatnya tidak diubah.
- Tenggat tetap. Kemajuan dan percobaan kuis di versi lama disimpan sebagai riwayat, tidak dipakai di versi baru. Percobaan kuis yang sedang berjalan ditutup.
- Tiap peserta diberi notifikasi, dan tindakannya tercatat di audit.

## 6. Sesi luar jadwal setelah absen pulang tidak ditutup lintas hari

- Kasusnya: pada satu hari kerja sudah ada sesi masuk–pulang yang lengkap, lalu ketukan berikutnya membuka sesi **luar jadwal**.
- Sesi seperti itu hanya boleh ditutup ketukan otomatis pada hari yang sama. Ketukan otomatis pada hari berikutnya dihitung masuk baru, dan sesi kemarin tetap menunggu pemeriksaan HR.
- Berlaku untuk kiosk arah otomatis dan ketukan mesin tanpa arah.
- Tidak berubah: shift terjadwal (termasuk malam), sesi luar jadwal pertama pada suatu hari (pekerja malam tanpa jadwal), dan pilihan arah yang dinyatakan sendiri.

## 7. "Salin minggu sebelumnya" memakai jam shift terbaru

- Yang disalin adalah susunan shiftnya; jam diambil dari pengaturan shift saat ini.
- Shift yang diarsipkan tetap dilewati.
