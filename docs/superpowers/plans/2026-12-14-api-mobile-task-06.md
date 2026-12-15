# API mobile: absensi, cuti, lembur, persetujuan

Untuk aplikasi Flutter (Task 06). Isinya layanan mandiri karyawan dan keputusan atasan; pengaturan HR
tetap di web.

## Keputusan

- Aturan bisnis tidak ditulis ulang: handler API memanggil use case yang sama dengan halaman web.
- Semua di bawah `/api/v1/hrms`, token platform, amplop `{"data": .., "correlation_id": ..}`.
- Setiap tulis (`POST`, `PUT`, `DELETE`) wajib `Idempotency-Key`: jaringan ponsel sering putus.
- Nama field mengikuti runtime (id berupa angka), bukan draf awal OpenAPI; kontraknya diperbarui.
- Berkas (selfie, bukti, lampiran) diambil lewat handler web yang sama, dengan pemeriksaan izin yang sama.
- Absen API mendukung `offline`, dengan aturan yang sama dengan web (72 jam, menunggu tinjauan).

## Endpoint

| Ruang | Endpoint |
| --- | --- |
| Absensi | `GET /attendance`; `DELETE /attendance/corrections/{id}`; `PUT /attendance/corrections/{id}/decision`; `GET /attendance/corrections/{id}/evidence` |
| Tinjauan absen | `GET /attendance/approvals`; `PUT /attendance/punches/{id}/review`; `GET /attendance/punches/{id}/selfie` |
| Tukar shift | `GET, POST /attendance/shift-swaps`; `DELETE /attendance/shift-swaps/{id}`; `PUT .../{id}/answer`; `PUT .../{id}/decision` |
| Cuti | `GET /time-off/{types,balances,requests,collective-days,calendar}`; `POST /time-off/requests`; `DELETE /time-off/requests/{id}`; `PUT .../{id}/decision`; `GET .../{id}/attachment` |
| Lembur | `GET, POST /overtime/requests`; `DELETE /overtime/requests/{id}`; `PUT .../{id}/decision` |
| Persetujuan | `GET /approvals` (cuti dan lembur) |

## Langkah

- [x] 1. Tes API cuti + persetujuan (merah), lalu implementasi.
- [x] 2. Tes API lembur (merah), lalu implementasi.
- [x] 3. Tes API absensi, koreksi, tinjauan, tukar shift, offline (merah), lalu implementasi.
- [x] 4. OpenAPI dan dokumen; tes kontrak memastikan tiap rute token tertulis di kontrak.
- [x] 5. Verifikasi penuh dan bersihkan database tes.
