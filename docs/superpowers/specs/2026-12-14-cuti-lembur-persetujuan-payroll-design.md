# Keputusan produk, persetujuan cuti dan lembur, dan simulasi payroll

**Tanggal:** 2026-12-14. **Status:** dikerjakan atas permintaan "bertindaklah sebagai product owner … dan terapkan". Semua keputusan di bawah adalah keputusan product owner sementara dan boleh diubah.

## 1. Pembanding: Mekari Talenta

Sumber: cuplikan hasil pencarian atas pusat bantuan Talenta (halamannya menolak pembacaan otomatis, jadi tidak dibaca penuh) dan blog resmi Talenta.

- [Cabang](https://help-center.talenta.co/hc/en-us/articles/11118635241753) dikelola di Settings > Company > Branch.
- [Lokasi kerja](https://www.talenta.co/blog/cara-menambah-lokasi-kerja-di-aplikasi-live-attendance-by-talenta/) adalah titik dan radius untuk absen; satu orang bisa punya [beberapa](https://help-center.talenta.co/hc/en-us/articles/56260970474777).
- [Job level](https://help-center.talenta.co/hc/en-us/articles/11121681340057) dan [grade/class](https://help-center.talenta.co/hc/en-us/articles/11158708431385) adalah dua data terpisah; batas gaji pada class hanya informasi.
- [Persetujuan](https://help-center.talenta.co/hc/en-us/articles/11371231766425) berlapis, ada delegasi, dan lapisan yang kosong diteruskan ke atas.
- Untuk lembur, Talenta membayar [yang lebih pendek](https://help-center.talenta.co/hc/en-us/articles/9351303115545-FAQs-Time-Management) antara durasi nyata dan yang disetujui.

## 2. Keputusan

| # | Pertanyaan | Keputusan | Alasan |
|---|---|---|---|
| K1 | Cabang | Unit organisasi milik platform (SSO), seperti sekarang | Sudah ada |
| K2 | Work location | Lokasi absensi (titik, radius, zona waktu) yang sudah ada | Sama dengan "lokasi kerja" Talenta |
| K3 | Site | Bukan entitas; istilah `site` di PRD berarti lokasi absensi | Tidak ada kebutuhan yang tidak sudah dipenuhi lokasi absensi (inferensi) |
| K4 | Employment policy | Aturan per topik (cuti, lembur) dengan syarat status kerja, masa kerja, dan level jabatan; bukan mesin kebijakan umum | Talenta memisahkan kebijakan per topik |
| K5 | Level vs grade | Terpisah. Level adalah angka yang sudah ada pada jabatan dan menentukan kelayakan lembur. Grade (golongan) dicatat bersama gaji karyawan, bertanggal berlaku, dan hanya informasi | Level = tanggung jawab, grade = golongan upah |

## 3. Mesin persetujuan (Task 006, irisan cuti dan lembur)

- Jenis pengajuan: cuti dan lembur. Tiap jenis punya aturan 1 atau 2 lapis (bawaan 1).
- Rute diambil saat pengajuan dibuat, dari struktur atasan yang sudah ada (termasuk delegasi), lalu disimpan. Perubahan struktur sesudahnya tidak mengubah pengajuan yang berjalan.
- Berurutan: lapis 2 baru menerima setelah lapis 1 setuju.
- Tidak ada atasan atau atasan tanpa akun: pengajuan jatuh ke pemegang izin kelola (HR). Tidak pernah tertahan tanpa pemilik dan tidak pernah disetujui otomatis.
- HR pemegang izin kelola boleh memutuskan pengajuan mana pun. Tidak ada yang boleh memutuskan pengajuannya sendiri.
- Menolak wajib disertai alasan. Pengaju boleh membatalkan selama masih menunggu.
- Penyetuju diberi tahu lewat lonceng.

Di luar irisan ini: SLA dan eskalasi otomatis, persetujuan paralel, pengumuman dan polling, pemindahan persetujuan absensi dan perubahan kerja yang sudah ada ke mesin ini.

## 4. Cuti

- Jenis cuti dibuat HR; tombol "Pakai aturan dasar" membuat cuti tahunan (12 hari kerja setelah 12 bulan), sakit (wajib surat dokter), melahirkan, dan cuti alasan penting UU 13/2003 pasal 93. **HR harus memeriksanya sebelum dipakai.**
- Saldo adalah buku besar (jatah, terpakai, penyesuaian, pembatalan), tidak pernah ditimpa.
- Jumlah hari = hari kerja dalam rentang: menurut roster bila ada, kalau tidak Senin sampai Jumat (atau Sabtu bila tenant 6 hari kerja), dikurangi hari libur yang dicatat.
- Pengajuan memesan saldo: yang menunggu ikut mengurangi sisa yang bisa diajukan.

Di luar irisan: setengah hari, carry-over dan kedaluwarsa, akrual bulanan, cuti bersama massal.

## 5. Lembur

- Diajukan karyawan dengan tanggal, jam mulai, jam selesai, dan alasan; boleh mundur paling lama 7 hari.
- Hari kerja: maksimal 4 jam sehari dan 18 jam seminggu (PP 35/2021 pasal 26). Hari libur dan istirahat mingguan tidak dibatasi aturan ini.
- Tenant boleh menetapkan batas level jabatan; jabatan pada level itu ke atas tidak mendapat upah lembur dan tidak bisa mengajukan (pasal 27).
- Yang dibayar = yang lebih pendek antara yang disetujui dan yang tercatat di absen. Tanpa absen pulang, lemburnya ditandai untuk diperiksa dan dipakai jam yang disetujui.
- Pengali (PP 35/2021 pasal 31), upah sejam = 1/173 upah sebulan (pasal 32):

| Hari | 2× | 3× | 4× |
|---|---|---|---|
| Kerja | jam 1 = 1,5×, berikutnya 2× | | |
| Libur, minggu 5 hari | jam 1–8 | jam 9 | jam 10–12 |
| Libur, minggu 6 hari | jam 1–7 | jam 8 | jam 9–11 |
| Libur resmi di hari terpendek (6 hari) | jam 1–5 | jam 6 | jam 7–9 |

Dasar upah: gaji pokok + tunjangan tetap; bila ada tunjangan tidak tetap dan pokok + tetap di bawah 75% dari keseluruhan, dipakai 75% dari keseluruhan.

## 6. Simulasi payroll (Task 007, irisan pertama)

- **Simulasi, bukan slip gaji**: tanpa PPh 21, BPJS, THR, kunci periode, atau pembayaran.
- Gaji (pokok, tunjangan tetap, tidak tetap) dicatat per karyawan dengan tanggal berlaku, hanya oleh pemegang `payroll.manage`, dan setiap perubahan tercatat di audit.
- Periode: bulan dipilih; tanggal cut-off tenant (kosong = bulan kalender).
- Per orang: upah dihitung per hari kerja dalam periode (menangani masuk, keluar, dan kenaikan di tengah periode), ditambah upah lembur yang disetujui, dikurangi cuti tanpa upah yang disetujui.
- Sebelum angka dipercaya, halaman menyebut yang belum beres: pengajuan menunggu, karyawan tanpa gaji, lembur tanpa absen pulang.
- Bisa diunduh CSV; unduhan tercatat di audit.

## 7. Izin baru

| Izin | Untuk | Peran bawaan |
|---|---|---|
| `leave.manage` | Jenis cuti, jatah, memutuskan cuti siapa pun | HR Officer, HR Manager |
| `overtime.manage` | Aturan lembur, memutuskan lembur siapa pun | HR Officer, HR Manager |
| `payroll.manage` | Gaji dan simulasi | HR Manager |

Mengajukan memakai `self.view` yang sudah ada.

## 8. Urutan pengerjaan

1. Mesin persetujuan (`approvals`).
2. Cuti, termasuk hari libur (`leave`).
3. Lembur (`overtime`).
4. Simulasi payroll, termasuk gaji dan grade (`payroll`).
5. Navigasi, panduan dan tur, dokumen, dan pemeriksaan menyeluruh.
