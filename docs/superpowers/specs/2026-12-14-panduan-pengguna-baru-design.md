# Panduan pengguna baru

**Disetujui:** 2026-12-14 ("kerjakan keduanya, daftar Mulai di sini dulu lalu tur sorot").

## Masalah

Pengguna baru tidak tahu urutan menyiapkan aplikasi. Contoh nyata: tenant masih kosong, halaman Absensi menjawab "Hubungi HR" padahal belum ada HR, sehingga buntu.

## Pendekatan

| Pendekatan | Untung | Rugi |
|---|---|---|
| Daftar "Mulai di sini" dari keadaan data | Mengatasi data kosong dan urutan antar halaman | Tidak menjelaskan tiap tombol |
| Tur sorot per halaman | Menjelaskan tiap fungsi di tempatnya | Tidak mengatasi data kosong |
| Keduanya (dipilih) | Saling menutup | Dua hal yang dirawat |

## Daftar "Mulai di sini"

- Di halaman Ringkasan. Langkah dan status selesainya dihitung server dari data tenant aktif; teksnya di frontend.
- Langkah menurut hak: admin atau HR melihat penyiapan (peran HR, struktur, karyawan, lokasi, shift, penugasan); semua orang melihat tiga langkah pribadi (akun tertaut, punya lokasi, absen pertama). Langkah yang belum boleh dikerjakan tampil terkunci dengan penjelasan siapa yang bisa.
- Struktur dan shift pilihan; yang lain wajib. Kartu hilang bila semua yang wajib selesai.
- Pesan buntu "Hubungi HR" di Absensi, Tim saya, dan Profil saya diberi tombol ke langkah yang bisa dilakukan orang itu.
- `analytics` membaca `employees`, `attendance`, dan `organization` lewat akarnya.

## Tur sorot

- Dibuat dengan komponen shadcn-vue (`Popover`, `Button`), tanpa pustaka tambahan.
- Tiap halaman menyebut langkah turnya bersama panduan yang sudah ada. Elemen yang tidak tampil (tanpa hak atau data kosong) dilewati.
- Mulai sendiri pada kunjungan pertama tiap halaman, bisa diulang dari kotak panduan, dan bisa dimatikan untuk semua halaman.
- "Sudah dilihat" disimpan di browser, sama seperti kotak panduan yang sekarang. Di perangkat lain tur muncul lagi.
- Tes memastikan setiap halaman punya tur dan setiap sasaran tur ada di halamannya.

## Bukan bagian ini

Video atau dokumentasi terpisah, analitik pemakaian, dan status tur yang tersimpan per akun.
