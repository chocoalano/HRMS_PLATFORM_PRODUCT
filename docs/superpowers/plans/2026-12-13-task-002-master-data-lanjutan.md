# Task 002 lanjutan: status kerja, aset, dokumen, export rahasia

**Spec:** `docs/TASKS/02_Master_Data_Karyawan_002/README.md`, PRD §2 (HR-01, HR-03, HR-05, HR-06).
**Cakupan (dipilih pemilik produk):** keempat bagian di bawah. Dokumen disimpan di disk privat server. Tanda tangan elektronik di luar cakupan (perlu akun penyedia).

Tiap bagian selesai sendiri: migration, domain, use case, HTTP, halaman, tes (gagal dulu), baris keputusan di `Domain_Modular_Architecture.md` §10. Semua di `src/domains/employees/` dan `resources/js/domains/employees/`.

## 1. Status kerja, kontrak, riwayat, pengingat

- `employment_changes`: jenis (`permanent`, `contract`, `probation`, `intern`, `freelance`), jabatan, departemen, akhir kontrak, tanggal efektif, alasan, pencatat, `applied_at`, pembatalan beserta alasannya. Baris hanya bertambah.
- Akhir kontrak wajib untuk `contract`, `probation`, `intern`; tidak boleh ada untuk `permanent`; tidak boleh sebelum tanggal efektif.
- Tanggal efektif hari ini atau lewat: langsung diterapkan. Mendatang: menunggu `employment:apply` harian, dan hanya yang belum diterapkan yang boleh dibatalkan. Yang sudah diterapkan dikoreksi dengan catatan baru.
- Jabatan/departemen karyawan hanya ikut berubah bila tidak ada catatan diterapkan yang tanggal efektifnya lebih baru.
- Lihat: `employees.view`. Catat dan batalkan: `employees.update`.
- `hr:remind` harian: H-30/14/7/1 untuk akhir kontrak (dan dokumen, bagian 3) ke pemegang `employees.update`, satu email per orang per organisasi; yang terlewat saat scheduler mati tetap terkirim sekali (`reminders_sent`).

## 2. Aset

- `employee_assets`: kategori (`laptop`, `phone`, `vehicle`, `access_card`, `other`), nama, nomor seri, kondisi, tanggal serah, tanggal dan kondisi kembali.
- Satu nomor seri tidak bisa sedang dipegang dua orang.
- Lihat: `employees.view`, atau `self.view` untuk miliknya. Ubah: `employees.update`.
- Karyawan Berhenti atau akan dihapus dengan aset belum kembali: peringatan.

## 3. Dokumen digital

- `employee_documents`: kategori (`ktp`, `npwp`, `kk`, `contract`, `sp1`, `sp2`, `sp3`, `kitas`, `passport`), nama asli, jenis, ukuran, sha256, kedaluwarsa, pengunggah, `deleted_at`.
- PDF/JPG/PNG dikenali dari isinya, paling besar 5 MB. Isi terenkripsi (`APP_KEY`) di disk privat, `tenants/<uuid>/documents/`. Folder itu harus ikut dicadangkan.
- Unggah, unduh, hapus: `employees.sensitive`; karyawan boleh mengunduh miliknya lewat `GET /profile/documents/{id}` (`self.view`). Daftar (tanpa isi): `employees.view`. Unggah, unduh, dan hapus tercatat di audit. Hapus tidak menghilangkan berkas.

## 4. Export data rahasia dan laporan

- `POST /employee-identity-exports`: `employees.export` **dan** `employees.sensitive`, tujuan wajib 10–200 huruf, tercatat di audit beserta tujuan, filter, dan jumlah. Berkas diawali baris "RAHASIA" berisi pengekspor, waktu, dan tujuan.
- Halaman Laporan (`employees.view`): kontrak berakhir ≤ 90 hari, karyawan aktif tanpa KTP atau kontrak, aset belum kembali dari yang Berhenti.

## Review Focus

- Catatan bertanggal mundur tidak boleh menimpa jabatan yang lebih baru.
- `employment:apply` dan `hr:remind` dijalankan dua kali: tidak menggandakan apa pun.
- Berkas berekstensi `.pdf` berisi HTML ditolak.
- Id karyawan/dokumen/aset milik organisasi lain: `404`.
- Nilai berawalan `=` pada export rahasia tidak menjadi rumus.
