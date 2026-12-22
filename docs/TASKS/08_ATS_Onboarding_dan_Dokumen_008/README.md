# Task 008 — ATS, Onboarding, dan Dokumen HR

**Status:** `PARTIAL_RUNTIME` (Fase A1: permintaan tenaga kerja; Fase A2a: kandidat, persetujuan data, CV, impor; Fase A2b: pipeline, wawancara, scorecard, talent pool; Fase A3: offer; Fase A4: konversi dan onboarding; Fase A5: laporan, retensi, dan penutupan celah)  
**Fase:** P3  
**Owner:** Recruiter + HR + IT/GA  
**Dependensi:** 002, 003, 006

## Yang sudah ada (Fase A1, 2026-12-16)

Permintaan tenaga kerja (`/ats/requisitions`):

- Draf berisi judul, departemen (opsional, yang belum diarsipkan), posisi, jumlah orang (1–1000), alasan, rentang gaji kotor per bulan per orang, dan tanggal target. Nomor `REQ-<tahun>-<urut>` per tenant. Kiriman ganda formulir menghasilkan satu draf.
- Persetujuan lewat Kotak persetujuan yang sama dengan cuti dan klaim (`approvals`): atasan pengaju menurut struktur, atau pemegang `ats.manage`. Pengaju tidak bisa memutuskan permintaannya sendiri. Aturan rantai dan batas waktu diatur di Kotak persetujuan.
- Status `draf → menunggu → disetujui/ditolak`, lalu `dibuka ↔ ditahan`, `ditutup` (dengan alasan), `terpenuhi` (otomatis saat jumlah dipekerjakan tercapai), dan `dibatalkan` (oleh pengaju selama draf atau menunggu).
- Kendali jumlah: sesudah disetujui, jumlah hanya bisa dikurangi, tidak di bawah yang sudah dipekerjakan. Tambahan orang memerlukan permintaan baru.
- Izin: `ats.request` (mengajukan, melihat dan mengubah miliknya), `ats.recruit` (melihat semua, membuka/menahan/menutup), `ats.manage` (memutuskan dan mengurangi jumlah). Bawaan: Staf HR mendapat `ats.request` dan `ats.recruit`; Manajer HR mendapat keduanya dan `ats.manage`; karyawan tidak mendapat apa pun (manajer lini diberi `ats.request` di halaman Izin).
- Setiap perubahan tercatat di audit (`ats.requisition_*`) dan outbox (`hrms.ats.requisition_*.v1`, tanpa angka gaji).

## Yang sudah ada (Fase A2a, 2026-12-16)

Kandidat (`/ats/candidates`, halaman rincian, dan `/ats/candidate-imports`), hanya untuk pemegang `ats.recruit`:

- Data: nama, email, nomor telepon (minimal salah satu), tanggal lahir, sumber, dan catatan sumber. Nomor `0812…`, `+62 812-…`, dan `62812…` dianggap sama; email tidak peka huruf besar/kecil.
- Email dan telepon disimpan terenkripsi (`APP_KEY`) dan dicari lewat HMAC berkunci yang berbeda di tiap tenant. Daftar tidak membawa kontak; membuka halaman rincian tercatat.
- Persetujuan data wajib saat kandidat dibuat: cara (tertulis, surel, lisan, formulir diunggah), tanggal, versi teks (`kandidat-v1`), dan bukti (wajib untuk formulir diunggah; PDF, PNG, atau JPG). Berlaku 12 bulan; yang baru dicatat dari halaman kandidat.
- CV PDF atau DOCX paling besar 5 MB, isinya diperiksa (DOCX bermakro ditolak), disimpan terenkripsi, mengunggah lagi menggantikan yang lama, dan tiap unduhan tercatat.
- Duplikat (email, telepon, atau nama + tanggal lahir) ditolak dengan tautan ke catatan yang ada; recruiter boleh menyimpan terpisah dengan menegaskannya, lalu menggabungkan dari halaman kandidat. Penggabungan memindahkan persetujuan, mengisi yang kosong, lalu mengosongkan catatan yang dilebur.
- Talent pool (tanda), daftar berhalaman dengan saringan sumber, status, dan talent pool; cari nama (sebagian) atau email/telepon (persis).
- Impor CSV/XLSX: template, pratinjau (baru, duplikat, galat) lalu konfirmasi; satu cara dan tanggal persetujuan untuk seluruh berkas; duplikat dilewati; satu galat membatalkan semuanya.
- Audit `ats.candidate_*` (tanpa data orang, hanya id dan nama field) dan outbox `hrms.ats.candidate_*.v1`. Pembukaan data, unduhan CV, dan unduhan bukti muncul di **Akses data rahasia** (halaman itu memerlukan izin `employees.sensitive`, yang tidak otomatis dimiliki Manajer HR).

## Yang sudah ada (Fase A2b, 2026-12-16)

- **Papan pipeline** per permintaan yang pernah dibuka (tombol **Papan pipeline** di halaman permintaan), untuk `ats.recruit`. Tahap bawaan: Applied, Screening, HR Interview, User Interview, Technical Test, Offering, Hired, Rejected; bisa diganti nama, ditambah, diurutkan, dan dihapus bila kosong. Kartu dipindahkan lewat menu yang bisa dipakai dengan papan ketik. Menolak wajib alasan; mundur boleh tanpa alasan. Tahap Hired dibatasi jumlah orang yang diminta. Kartu yang sudah dipindahkan orang lain tidak ditimpa.
- **Lamaran**: dari papan, halaman kandidat, atau talent pool. Butuh persetujuan data yang berlaku dan permintaan berstatus dibuka. Halaman lamaran berisi tahap, riwayat, wawancara, dan penilaian.
- **Wawancara**: tanggal, jam (zona perusahaan), tempat, catatan, kriteria berbobot, 1 sampai 10 pewawancara; lonceng ke pewawancara; undangan `.ics`.
- **Penilaian**: skor 1 sampai 5 per kriteria, total dari 100, dikirim sekali. Pewawancara tidak melihat skor orang lain sebelum mengirim miliknya.
- **Wawancara saya** (`ats.evaluate`): hanya lamaran yang ditugaskan, tanpa kontak kandidat.
- **Talent pool**: daftar kandidat bertanda, dengan lamarannya dan tombol **Lamarkan**.
- Status kandidat menjadi `Ditolak` atau `Mundur` saat seluruh lamarannya berakhir (awal jam retensi) dan kembali `Aktif` saat dilamarkan lagi.
- Audit `ats.application_*`, `ats.stage*`, `ats.interview_*`, `ats.scorecard_submitted` dan outbox `hrms.ats.*.v1`, hanya berisi id.

## Yang sudah ada (Fase A3, 2026-12-16)

- **Offer** di halaman lamaran, untuk `ats.recruit` dan `ats.manage`: templat surat, jabatan, gaji kotor per bulan, tanggal mulai, batas jawaban. Riwayat versi; hanya satu versi yang berlaku.
- **Di atas maksimum permintaan**: harus diajukan dan disetujui di Kotak persetujuan oleh orang lain sebelum bisa dikirim. Gaji sama dengan maksimum tidak perlu.
- **Kirim** membekukan isi surat; **Unduh PDF** lalu teruskan sendiri (HRMS tidak mengirim surel ke kandidat). Setiap unduhan tercatat di Akses data rahasia. Penyedia tanda tangan masih simulasi.
- **Jawaban** dicatat staf: diterima, ditolak (wajib alasan), atau tidak dijawab (wajib alasan). Yang diterima menghabiskan satu kursi.
- **Kedaluwarsa** otomatis setelah hari terakhir menurut zona perusahaan, dengan pengingat lonceng ke pengirim 2 hari sebelumnya (`ats:offers-due`, butuh `schedule:work` atau cron `schedule:run`).
- Templat dokumen mendapat isian `{{salary}}` (gaji) dan `{{offer_expires_on}}` (batas jawaban offer).
- Audit `ats.offer_*` dan outbox `hrms.ats.offer_*.v1`, tanpa nama dan gaji.

## Yang sudah ada (Fase A4, 2026-12-17)

- **Jadikan karyawan** dari lamaran di tahap Hired (`ats.manage` dan `employees.create` atau `employees.view`): terisi dari kandidat dan offer, cek duplikat NIK/email/telepon, data baru atau tautkan ke data lama, sekali jalan dan utuh. Gaji ke `payroll` atau menjadi tugas; CV dipindahkan ke dokumen karyawan atau tetap di rekrutmen sampai masa simpan habis; data kontak kandidat dihapus dari rekrutmen.
- **Status "Belum mulai"** sampai tanggal masuk (`employees:start`, tiap jam), atau **Aktifkan sekarang**. Undangan masuk mulai H-7.
- **Tugas onboarding** dari templat per departemen: pemilik HR/IT/GA/karyawan/atasan, tenggat terhadap hari pertama, prasyarat, berkas bukti.
- **Onboarding** (papan kesiapan email, laptop, kartu akses, dokumen, orientasi), **Tugas onboarding** (tugas sendiri), **Templat tugas**.
- **Pengingat** `ats:onboarding-due` pukul 07.15 WIB: H-1 ke pemilik, terlambat ke pemilik dan HR.
- Audit `ats.candidate_converted` dan `ats.onboarding_*`, outbox `hrms.ats.candidate_converted.v1` dan `hrms.ats.onboarding_task_completed.v1`, tanpa nama dan gaji.

## Yang sudah ada (Fase A5, 2026-12-17)

- **Laporan rekrutmen** (`/ats/reports`): waktu merekrut, corong dan drop-off, sumber (konversi dan biaya per karyawan), umur pipeline dan permintaan, penerimaan offer, tugas onboarding terlambat, kesiapan hari pertama. `ats.manage` melihat semua; `ats.recruit` hanya corong dan biaya sumber. Unduhan CSV diaudit dan tanpa nama orang.
- **Publikasi lowongan** di halaman permintaan: kanal, tautan, tanggal. Hanya catatan; tidak ada yang dikirim ke luar.
- **Retensi data kandidat** (`/ats/retention-settings`, `ats.manage`): masa simpan 1–12 bulan (bawaan 12) dan *anonimkan* atau *hapus*; `ats:retention` tiap hari pukul 01.00 WIB. Kandidat yang dipekerjakan tidak dihapus, hanya CV, bukti, dan catatannya.
- **Permintaan kandidat** (cabut persetujuan atau hapus data) dicatat di halaman kandidat; berlaku seketika, data dibuang pada jalannya retensi berikutnya.
- **Ubah jadwal wawancara**, **pengingat scorecard** (`ats:scorecards-due`, 08.00 WIB), **CV tanpa kontak** untuk pewawancara, **Akhiri semuanya** pada permintaan yang berakhir, dan jawaban offer lewat **webhook** penyedia tanda tangan.
- Teks persetujuan menjadi `kandidat-v2`; yang dicatat dengan `kandidat-v1` tidak disimpan lebih lama daripada 12 bulan sejak diperoleh.

`ats:retention` dan `ats:scorecards-due` memerlukan `schedule:work` atau cron `schedule:run`.

## Belum ada

- Pengiriman offer ke kandidat oleh HRMS dan tanda tangan elektronik tersertifikasi (penyedia masih simulasi; webhook offer belum diuji terhadap penyedia nyata).
- Onboarding: mengubah atau menambah tugas yang sudah dibuat, membatalkan konversi, integrasi tiket IT/GA.
- Pipeline: seret-lepas, dan penutupan otomatis lamaran (penutupan hanya atas pilihan lewat **Akhiri semuanya**). Lamaran yang dibiarkan berjalan pada permintaan macet tidak pernah jatuh tempo retensi.
- Retensi tidak menjangkau berkas yang sudah diunduh atau diteruskan ke luar, dan salinan di penyedia tanda tangan.
- Kandidat tidak punya halaman sendiri: permintaan cabut atau hapus selalu dicatat staf.
- Halaman karier publik, bursa kerja, sinkronisasi kalender (di luar cakupan).
- API bearer dan aplikasi mobile untuk permintaan tenaga kerja: permintaan sengaja tidak muncul di `GET /api/v1/hrms/approvals`.

## Panduan Fase A5

### Pengelola rekrutmen (`ats.manage`)

1. Buka **Rekrutmen → Laporan rekrutmen**, pilih periode, **Tampilkan**. Tombol **CSV** mengunduh tabelnya.
2. Buka **Retensi data kandidat**, atur masa simpan dan mode, **Simpan**. Menurunkan masa simpan atau memilih *Hapus* meminta penegasan, dan yang sudah dibuang tidak bisa dikembalikan.

### Recruiter (`ats.recruit`)

1. Di halaman permintaan, **Catat publikasi**. Di halaman laporan, **Catat biaya** tiap sumber.
2. Bila kandidat mencabut persetujuan atau meminta datanya dihapus, buka halaman kandidat, **Catat permintaan kandidat**. Salah catat dibatalkan di kartu yang sama sebelum retensi berjalan.
3. Unggah **CV tanpa kontak** bila pewawancara perlu membacanya; hapus sendiri kontaknya sebelum mengunggah.
4. **Ubah jadwal** di halaman lamaran selama belum ada penilaian; unduh ulang `.ics`.
5. Setelah permintaan ditutup atau terpenuhi, **Akhiri semuanya** supaya masa simpan data pelamar lain mulai dihitung.

### Bila ada yang tidak berjalan

- Data belum dibuang: periksa `schedule:run`, dan lihat kalimat di kartu **Penyimpanan data** (lamaran yang masih berjalan menahan hitungan).
- Offer ditandatangani tetapi tidak menjadi diterima: pengirim offer mendapat lonceng; periksa kursi dan persetujuan data, lalu catat jawabannya sendiri.

## Panduan Fase A4

### HR (`ats.manage`)

1. Sekali saja: di **Kelola akses** beri orang IT/GA izin mengerjakan onboarding (`onboarding.work`), lalu di **Onboarding → Templat tugas** atur daftar tugas dan penanggung jawabnya.
2. Di lamaran pada tahap Hired, **Jadikan karyawan**. Periksa data, isi nomor karyawan dan jenis hubungan kerja. Bila orangnya sudah tercatat, **Tautkan**.
3. Di **Onboarding**, buka karyawannya: beri penanggung jawab tugas yang belum ada, pantau yang terlambat.
4. Mulai seminggu sebelum hari pertama, **Undang masuk**. Statusnya aktif sendiri pada tanggal mulai.

### Pemilik tugas (IT, GA, atasan, karyawan baru)

1. Buka **Rekrutmen → Tugas onboarding** (atau dari lonceng).
2. **Selesaikan**, unggah bukti bila diminta. Tugas yang menunggu tugas lain belum bisa diselesaikan.

### Bila konversi ditolak

- "Kursi sudah penuh": periksa offer diterima lain pada permintaan yang sama.
- "Persetujuan data tidak berlaku": catat persetujuan baru di halaman kandidat.
- "Sudah tercatat sebagai karyawan" padahal tidak ada di daftar cocok (NIK sama, email dan telepon beda): samakan email atau teleponnya di data karyawan, lalu tautkan.

## Panduan Fase A3

### HR (templat)

Templat dokumen memerlukan izin data karyawan rahasia (`employees.sensitive`), yang tidak otomatis dimiliki Manajer HR.

1. Buka **Templat dokumen**, buat surat penawaran, sisipkan isian nama lengkap, jabatan, gaji, tanggal mulai, dan batas jawaban. Jangan memakai NIK atau tanggal berakhir: kandidat belum punya keduanya.

### Recruiter (`ats.recruit`)

1. Buka halaman lamaran, kartu **Offer**, **Buat offer**, simpan draf, periksa **Lihat surat**.
2. Bila gaji di atas maksimum permintaan, **Ajukan persetujuan** dan tunggu. Selain itu langsung **Kirim offer**.
3. **Unduh PDF**, teruskan sendiri ke kandidat, lalu **Catat diterima**, **Catat ditolak**, atau **Tidak ada jawaban**.
4. **Ubah** membuat versi baru bila yang lama sudah diajukan atau dikirim; **Tarik** membatalkannya.

### Penyetuju

1. Buka **Kotak persetujuan**, periksa selisih di atas maksimum, **Setujui** atau **Tolak** dengan alasan.

## Panduan Fase A2b

### Recruiter (`ats.recruit`)

1. Buka permintaan yang **Dibuka**, lalu **Papan pipeline**. **Masukkan kandidat**, atau dari halaman kandidat **Lamarkan ke lowongan**.
2. Pindahkan lewat tombol tiga titik pada kartu (bisa dengan papan ketik). **Atur tahap** untuk mengganti nama, menambah, mengurutkan, atau menghapus.
3. Buka nama kandidat, **Jadwalkan wawancara**, pilih pewawancara. Bila muncul peringatan "belum bisa mengisi penilaian", beri orang itu akun dan izin `ats.evaluate` di halaman **Izin**.
4. Setelah permintaan terpenuhi atau ditutup, **Tolak** atau **Catat mundur** lamaran yang masih berjalan agar masa simpan datanya mulai dihitung.

### Pewawancara (`ats.evaluate`)

1. Buka **Rekrutmen → Wawancara saya** (atau tautan di lonceng), unduh **Undangan .ics** bila perlu.
2. **Isi penilaian**, periksa sekali lagi, lalu kirim. Skor orang lain tampil setelahnya.

## Panduan Fase A2a

### Recruiter (`ats.recruit`)

1. Buka **Rekrutmen → Kandidat**. **Tambah kandidat**: isi data, pilih sumber, lalu cara dan tanggal persetujuan setelah kandidat benar-benar menyetujui kalimat yang tampil.
2. Bila muncul peringatan duplikat, buka catatan yang ada. Simpan terpisah hanya bila memang orang lain.
3. Di halaman kandidat: unggah CV, catat persetujuan baru, masukkan ke talent pool, dan **Gabungkan** bila muncul Kemungkinan duplikat.
4. Banyak sekaligus: **Impor berkas** → unduh template → pilih berkas, cara, dan tanggal persetujuan → **Periksa berkas** → perbaiki galat → **Impor**. Kelompokkan berkas menurut cara dan tanggal persetujuannya.

## Panduan Fase A1

### Manajer lini (`ats.request`)

1. Buka **Rekrutmen → Permintaan tenaga kerja**, pilih **Buat permintaan**, simpan draf.
2. Buka draf itu, periksa, lalu **Ajukan**. Setelah diajukan isinya tetap; **Batalkan** bila keliru selama masih menunggu.

### Atasan pengaju / HR (`ats.manage`)

1. Buka **Kotak persetujuan** (atau halaman permintaannya), pilih **Setujui** atau **Tolak** dengan alasan.
2. **Ubah jumlah** hanya untuk mengurangi.

### Recruiter (`ats.recruit`)

1. Buka permintaan yang disetujui lalu **Buka rekrutmen**.
2. **Tahan**, **Lanjutkan**, atau **Tutup** (dengan alasan) sesuai keadaan.

## Architecture placement

- Backend owner: `src/domains/ats`; secure document/e-sign provider memakai `src/shared/files` dan `src/domains/integrations`.
- Frontend owner: `resources/js/domains/ats` dan employee document screens di public contract employees.
- Candidate data tidak boleh masuk ke `employees` repository sebelum conversion service berhasil.

## Fondasi

- Candidate identity, consent, and talent-pool privacy dipisahkan dari employee/SSO identity sampai conversion disetujui.
- Hiring flow memakai requisition approval dan headcount/budget control.
- Hired candidate dikonversi terkontrol ke employee draft; tidak boleh membuat identity global tanpa SSO-AUTH.

## Masterdata

- Job requisition, department/position, headcount, budget, job post/channel.
- Candidate, resume, source, consent, pipeline stage, interview plan/scorecard.
- Offer version, signer, expiry, response/ghosting reason.
- Onboarding checklist: HR, IT, GA, employee, due date, dependency, evidence.
- Document template, merge fields, e-sign provider ID/status, signed artifact/expiry.

## Logika bisnis

1. Requisition harus disetujui sebelum publish.
2. Candidate pipeline menyimpan stage history, evaluator, score, and reason; deduplication mencegah candidate duplicate.
3. Offer memiliki expiry/reminder/e-sign; decline/ghosting dicatat sebagai reason.
4. Hired conversion memetakan field, melakukan duplicate check, membuat employee draft, dan mengirim onboarding task.
5. Contract/letter template memakai versioned merge field, signed webhook, dan secure artifact.

## Integrasi & pelaporan

- Career page/portal adapter, calendar interview, e-sign provider webhook, IT/GA task integration, SSO invitation/app-access setelah employee eligible.
- Reports: time-to-hire, cost/source conversion, pipeline aging/drop-off, offer acceptance, onboarding overdue, equipment/email/access readiness.
- Audit: candidate consent, field access, interviewer score, offer signature, conversion mapping.

## Goals penerapan

- Tidak ada CV tercecer di email personal.
- Hired candidate tidak perlu diinput ulang manual.
- Hari pertama employee memiliki owner dan status untuk email, laptop, badge, dokumen, dan orientation.
- HR dapat menyajikan funnel dan time-to-hire tanpa menggabungkan spreadsheet.

## Dokumentasi penggunaan

### Recruiter

1. Buat requisition, minta approval, publish channel.
2. Masukkan/import candidate, jadwalkan interview, isi scorecard.
3. Kirim offer, pantau signature/expiry.
4. Convert Hired dan review employee draft/onboarding checklist.

### HR/IT/GA

- Kerjakan task sesuai dependency/SLA, upload evidence, dan eskalasi overdue.

### Troubleshooting

- Candidate duplicate: cek email/phone/source history.
- Conversion gagal: cek mapping, duplicate employee, required consent.
- E-sign tidak berubah: cek webhook signature/event ID/retry queue.


## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9). Dicentang hanya yang sudah diperiksa; tes struktur (`src/testing/architecture_tests.rs`, `resources/js/architecture.test.ts`), `cargo test` penuh, dan `npm test` **tidak dijalankan** atas permintaan pengguna.

- [ ] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya. *(Diikuti, tetapi tes struktur belum dijalankan.)*
- [ ] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`. *(Diikuti, tetapi tes struktur belum dijalankan.)*
- [x] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key. *(Belum dinilai: pekerjaan terjadwal A3–A5 adalah perintah konsol per tenant, bukan job antrean.)*
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya. *(Kosong, galat formulir, dan 403/404 diuji; state pending belum punya tes.)*
- [x] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus. *(`types:check`, `check`, `build`, clippy, dan tes modul yang diubah lulus; `cargo test` penuh dan `npm test` tidak dijalankan.)*
