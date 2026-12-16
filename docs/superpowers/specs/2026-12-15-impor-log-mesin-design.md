# Rancangan: impor log mesin (Excel, pemetaan kolom, masuk/pulang otomatis)

Tanggal: 2026-12-15. Fase 1 dari empat fase penutupan celah absensi terhadap Talenta.

## Tujuan

Log dari mesin absensi apa pun bisa diunggah apa adanya, termasuk yang tidak menyebut masuk atau pulang, tanpa membanjiri antrean tinjauan.

**Termasuk:** `.xlsx` dan `.xls`, profil pemetaan kolom, pemetaan saat unggah, pratinjau, penentuan masuk/pulang dari waktu.
**Tidak termasuk:** ADMS `/iclock` dan connector (Fase 2), whitelist jaringan (Fase 3), kiosk dan pengenalan wajah (Fase 4).

## Pendekatan

| | Cara | Untung | Rugi |
|---|---|---|---|
| **A (dipilih)** | Arah ditentukan saat diterima; absen tetap tidak pernah diubah | Perubahan kecil | Perlu aturan untuk file yang datang tidak berurutan |
| B | Ketukan mentah disimpan, arah dihitung saat dibaca | Tidak peduli urutan | `evaluate` dan semua pembacanya berubah |
| C | Selang-seling masuk/pulang | Paling sederhana | Salah bila jumlah ketukan ganjil |

## Keputusan

- Semua baris diurutkan menurut waktu per karyawan sebelum dipasangkan.
- Otomatis bila profil memintanya, atau file tidak pernah menyebut "pulang". Selain itu status dipercaya.
- Debounce 3 menit; ketukan yang diabaikan dihitung, tidak disimpan.
- Jendela shift 2 jam sebelum mulai sampai 6 jam setelah selesai; di antara dua shift diambil batas terdekat.
- Ketukan pertama masuk, sisanya pulang. Satu-satunya ketukan setelah tengah shift dibaca pulang.
- Tanpa roster: per tanggal kalender. Melewati tengah malam disambung bila ketukan kedua sebelum pukul 04.00 (paling lama 18 jam sejak masuk), atau masuk setelah pukul 12.00 dan pulang sebelum pukul 12.00 (paling lama 13 jam).
- **Tinjauan:** pasangan masuk–pulang dari mesin, termasuk kiriman API, diterima tanpa menunggu tinjauan (tetap "di luar jadwal"). Ketukan tunggal menunggu tinjauan, dan dilepas otomatis begitu pasangannya tiba. Masuk pada shift berjadwal tidak pernah menunggu.
- Batas: 5 MB dan 20.000 baris per unggahan; 62 hari ke belakang tetap.

Catatan: aturan lewat tengah malam lebih sempit daripada rancangan yang dipresentasikan ("paling lama 18 jam"). Dengan 18 jam saja, orang yang lupa mengetuk datang pada pukul 17.00 akan dipasangkan dengan kedatangan besok paginya, dan kesalahannya berantai ke hari-hari berikutnya.
