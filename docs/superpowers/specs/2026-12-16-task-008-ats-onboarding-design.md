# Rancangan Task 008 — ATS, Onboarding, dan Dokumen HR

Tanggal: 2026-12-16. Status: **menunggu persetujuan**. Sumber: `docs/TASKS/08_ATS_Onboarding_dan_Dokumen_008/README.md`, PRD ATS-01 s.d. ATS-03 dan HR-04, `Domain_Modular_Architecture.md`. Kode yang diperiksa: domain `ats` (kerangka kosong), `employees` (templat surat, tanda tangan, dokumen, offboarding, akses SSO), `approvals`, `organization`.

## 1. Maksud

Rekrutmen berjalan di satu tempat dari lowongan sampai hari pertama: permintaan tenaga kerja disetujui, kandidat berjalan di pipeline dengan skor wawancara, offer ditandatangani, kandidat yang diterima menjadi karyawan tanpa diketik ulang, dan hari pertama punya pemilik serta status untuk email, laptop, kartu akses, dokumen, dan orientasi. Tidak ada CV di email pribadi; HR bisa menyajikan funnel dan time-to-hire tanpa menggabung spreadsheet.

## 2. Tujuan, bukan-tujuan, anti-tujuan

**Tujuan.** (1) Requisition dengan persetujuan dan kendali headcount sebelum dipublikasikan. (2) Kandidat dimasukkan recruiter (satu per satu atau impor CSV) dengan deduplikasi, persetujuan data pribadi, dan CV tersimpan aman. (3) Pipeline dengan riwayat tahap, rencana wawancara, scorecard, talent pool. (4) Offer berversi dengan masa berlaku, pengingat, tanda tangan, alasan menolak/tidak menjawab. (5) Konversi terkontrol menjadi karyawan (draf) dengan cek duplikat. (6) Checklist onboarding lintas HR/IT/GA/karyawan dengan pemilik, tenggat, ketergantungan, bukti. (7) Laporan funnel dan kesiapan hari pertama. (8) Audit atas persetujuan, akses bidang, skor, tanda tangan offer, pemetaan konversi.

**Bukan-tujuan (fase ini).** Halaman karier publik dan distribusi ke bursa kerja; tautan pengisian data mandiri untuk kandidat (permukaan tanpa login yang sama berisikonya, ditunda bersama halaman karier); sinkronisasi kalender nyata (hanya berkas undangan `.ics`); integrasi tiket IT/GA nyata (hanya tugas di HRMS dan port adaptor); tanda tangan elektronik tersertifikasi (memakai penyedia simulasi yang ada; penyedia nyata butuh kontrak perusahaan); aplikasi mobile ESS; pembuatan akun identitas global (tetap lewat SSO-AUTH).

**Anti-tujuan (gagal walau secara teknis jalan).** Data kandidat masuk ke tabel karyawan sebelum konversi berhasil; akun SSO terbuat tanpa karyawan yang memenuhi syarat; evaluator melihat skor evaluator lain sebelum menyerahkan miliknya; kandidat yang ditolak disimpan tanpa batas; konversi diam-diam menimpa karyawan yang sudah ada.

## 3. Batasan

- Arsitektur modular: pemilik backend `src/domains/ats`, frontend `resources/js/domains/ats`. Dokumen arsitektur diubah lebih dulu bila perlu tempat baru. Port tidak boleh bernama `repository()`. Tes arsitektur tidak dilonggarkan.
- Basis data per tenant: migrasi baru di `database/tenant/`, `tenant_id` di tiap tabel, tanpa kunci asing ke tabel pusat; `NEWEST_MIGRATION` dinaikkan; migrasi terapan tidak diubah.
- Setiap mutasi: keputusan audit, peristiwa outbox, idempotensi, transaksi, dicatat di tabel §10 dokumen arsitektur.
- UI hanya shadcn-vue, berbahasa Indonesia, tiap halaman punya `guide` dan `tour`, dan keadaan memuat/kosong/galat/tanpa izin.
- Tanggal bisnis memakai `tenancy::today()` (zona tenant). Berkas lewat `shared/files` (vault terenkripsi). Rahasia lewat `Encrypted<String>`.
- Data kandidat adalah data pribadi (UU PDP): persetujuan tercatat berversi dengan tujuan, masa simpan, penghapusan.

## 4. Pendekatan yang dipertimbangkan

1. **Satu domain `ats` memuat semuanya** (requisition, kandidat, offer, konversi, onboarding), dikerjakan berfase seperti Task 007. *Dipilih.* README menetapkan `ats` sebagai pemilik; onboarding lahir dari konversi dan tidak punya alur mandiri; satu domain menjaga konversi dan checklist dalam satu transaksi.
2. Dua domain, `ats` dan `onboarding`. Batas lebih rapi dan checklist bisa dipakai di luar rekrutmen (mis. mutasi), tetapi menambah port lintas domain untuk satu transaksi dan perlu perubahan dokumen arsitektur. Ditunda: bila checklist mutasi diminta, ekstrak saat itu.
3. Kandidat langsung sebagai karyawan berstatus calon. Paling sedikit kode, tetapi mencemari data karyawan dengan ribuan calon yang ditolak dan melanggar syarat "tidak boleh masuk employees sebelum konversi berhasil". Ditolak.

## 5. Keputusan desain

**Fase (berurutan, tiap fase diverifikasi sebelum berikutnya):**
- **A1 Requisition.** Permintaan oleh manajer (posisi, departemen, jumlah, alasan, rentang anggaran, target tanggal), persetujuan lewat domain `approvals` (jenis permintaan baru), kendali headcount: jumlah yang disetujui tidak boleh dilampaui oleh jumlah dipekerjakan; status `draft → pending → approved → open → on_hold → filled/closed/cancelled`. Hanya `approved` yang bisa `open` (dipublikasikan secara internal: terlihat recruiter dan menjadi sasaran kandidat).
- **A2 Kandidat dan pipeline.** Kandidat dengan sumber, CV (pdf/docx, batas ukuran, vault), persetujuan berversi, deduplikasi (email dan telepon ternormalisasi, nama + tanggal lahir bila ada; hasil duplikat ditawarkan gabung/tolak, tidak diam-diam), impor CSV dengan pratinjau dan laporan baris (pola impor karyawan). Tahap yang dapat dikonfigurasi per requisition dengan bawaan Applied → Screening → HR Interview → User Interview → Technical Test → Offering → Hired / Rejected; riwayat tahap (siapa, kapan, alasan); rencana wawancara (peserta, jadwal, berkas `.ics`); scorecard dengan kriteria berbobot; skor evaluator tersembunyi dari evaluator lain sampai miliknya diserahkan; talent pool dengan pencarian dan masa simpan.
- **A3 Offer.** Offer berversi (gaji, tanggal mulai, masa berlaku) dari templat surat `employees` yang ada dan penyedia tanda tangan yang ada; kedaluwarsa otomatis dan pengingat (penjadwal), alasan menolak/tidak menjawab; persetujuan internal atas offer di atas batas anggaran requisition.
- **A4 Konversi dan onboarding.** Konversi `Hired → karyawan` oleh HR: pemetaan bidang tercatat, cek duplikat karyawan (NIK/email/telepon), syarat persetujuan data, membuat karyawan (draf, lihat §6) dan paket checklist onboarding dari templat (pemilik HR/IT/GA/karyawan/atasan, tenggat relatif tanggal mulai, ketergantungan, bukti berkas). Undangan SSO/akses aplikasi memakai layanan akses `employees` yang ada, hanya setelah karyawan memenuhi syarat dan HR menekan undang.
- **A5 Laporan, audit, dokumen, uji.** Waktu sampai dipekerjakan, funnel dan drop-off per tahap, konversi per sumber, umur pipeline, penerimaan offer, onboarding terlambat, kesiapan hari pertama (email/laptop/kartu/dokumen/orientasi); CSV aman (`safe_cell`); uji peramban sungguhan; README, panduan.

**Izin.** `ats.request` (manajer lini: mengajukan dan melihat requisition miliknya), `ats.recruit` (recruiter: kandidat, pipeline, offer), `ats.evaluate` (evaluator: kandidat yang ditugaskan, skor sendiri), `ats.manage` (HR: persetujuan, konversi, templat, laporan), `onboarding.work` (pemilik tugas). Peran bawaan ditentukan builder dengan alasan dan dicatat; hitungan izin di tes diperbarui.

**Kepemilikan data pribadi.** CV dan catatan di vault terenkripsi; telepon/email kandidat dienkripsi bila dapat dicari lewat hash (pola `Encrypted`); akses bidang sensitif diaudit; kandidat ditolak/tidak diproses dihapus atau dianonimkan setelah masa simpan yang diatur tenant (bawaan 12 bulan, dapat diperpanjang dengan persetujuan baru).

## 6. Hal yang perlu diputuskan builder (dengan alasan tertulis)

- **Calon karyawan.** `EmployeeStatus` hanya `Active/Inactive/Terminated/Resigned`; tidak ada draf. Usul: karyawan dibuat `Inactive` dengan tanggal bergabung = tanggal mulai, ditautkan ke kandidat; HR mengaktifkan saat hari pertama (aktivasi dapat otomatis di tanggal mulai). Builder memeriksa apakah `Inactive` dipakai untuk arti lain (cuti panjang, nonaktif) dan apakah laporan, payroll, absensi akan salah menghitungnya; bila ya, usulan status baru dengan daftar semua kueri yang terdampak.
- **Penugasan tugas IT/GA** ke orang atau peran, dan notifikasi (lonceng yang ada).
- **Bentuk templat checklist** (per posisi/departemen atau satu bawaan).
- **Peran bawaan** untuk izin baru.

## 6a. Keputusan saya (dari pemeriksaan pembangun independen; mohon dikoreksi bila keliru)

1. **Tanpa permukaan untuk kandidat, semua tercatat oleh staf.** *Persetujuan data:* recruiter mencatat bahwa persetujuan diperoleh, dengan cara (tertulis, surel, lisan, formulir diunggah), tanggal, versi teks persetujuan, dan berkas bukti opsional. Catatan ini sah sebagai syarat konversi hanya bila cara dan versi tercatat; keabsahan hukumnya tanggung jawab perusahaan dan dinyatakan di UI. *Offer:* HRMS membuat PDF dari templat yang ada dan penyedia tanda tangan yang ada (simulasi; penyedia nyata kelak lewat adaptor dan webhook bertanda tangan yang sudah ada). HR mencatat jawaban kandidat (diterima/ditolak/tidak menjawab) secara manual dengan alasan, atau webhook penyedia bila ada. *HRMS tidak mengirim surel ke kandidat pada fase ini*: tautan atau berkas offer dikirim HR sendiri; pengingat kedaluwarsa dan tenggat dikirim ke recruiter lewat lonceng. Alasannya: tidak ada pengiriman tak diminta ke orang yang belum menjadi karyawan, dan tidak ada permukaan baru yang harus diamankan.
2. **Konversi membuat karyawan dari data dasar kandidat; kekurangannya dilengkapi HR di formulir konversi dan sisanya menjadi tugas onboarding "Lengkapi data karyawan"** (alamat, rekening, NPWP/BPJS, dst. mengikuti halaman karyawan yang ada). Validator karyawan tidak dilonggarkan; konversi hanya meminta bidang yang diwajibkan karyawan. *Gaji* di offer disimpan di offer. Setelah HR menegaskan di formulir konversi, nilainya diajukan ke layanan gaji per karyawan milik `payroll` (berlaku mulai tanggal mulai) lewat antarmuka publik domain itu, bukan tulis langsung; bila tidak tersedia secara bersih, ia menjadi tugas onboarding bagi admin payroll dengan nilai terisi lebih dulu.
3. **Izin keempat ditambah: `ats.request`** (manajer lini mengajukan dan melihat requisition miliknya). Kendali headcount hanya membandingkan jumlah disetujui dengan jumlah dipekerjakan pada requisition itu; tidak ada sumber rencana headcount tingkat organisasi di sistem, jadi tidak dikarang. Hubungan ke `organization` hanya membaca departemen dan posisi untuk validasi.
4. **Retensi:** jam mulai berdetak sejak kandidat berstatus ditolak/mundur/tidak diproses. Tenant memilih *anonimkan* (bawaan; agregat funnel tetap benar) atau *hapus*. Perpanjangan dicatat staf dengan cara memperoleh persetujuan baru (seperti butir 1) dan berlaku satu masa simpan lagi. Kandidat yang dipekerjakan: catatan kandidat dipertahankan minimal (tahap, sumber, tanggal; tanpa duplikasi data kontak melebihi karyawan); CV dan dokumen dipindahkan sebagai dokumen karyawan bila HR memilih, selain itu dihapus pada masa simpan.
5. **Rentang anggaran adalah rentang gaji bulanan kotor per orang (min–maks).** Offer di atas maksimum memerlukan persetujuan kedua lewat domain `approvals` dengan rantai yang sama dengan requisition (HR); batasnya diuji dengan tes tabel.
6. **Tahap adalah salinan per requisition** dari bawaan tenant saat dibuat. Tahap boleh diganti nama, ditambah, atau diurutkan ulang; tidak boleh dihapus selama ada kandidat di dalamnya. Riwayat menyimpan id dan nama tahap saat itu.

## 7. Cara menguji

Tes tabel untuk aturan murni (headcount, deduplikasi, kedaluwarsa offer, penjadwalan tenggat berdasarkan ketergantungan, penyembunyian skor); tes alur HTTP dengan jaminan isolasi tenant dan izin (403/404); tes konversi atomik (gagal di tengah tidak meninggalkan karyawan setengah jadi); uji peramban sungguhan tiap fase pada tenant uji berawalan `e2e-` yang dihapus sesudahnya; gerbang akhir: clippy, `cargo test` penuh, `npm run types:check`, `npm test`, `npm run check`, `npm run build`, DB/role tes bersih versus baseline.

## 8. Yang tidak akan bisa diselesaikan dengan kode

Penyedia tanda tangan tersertifikasi nyata, halaman karier dan bursa kerja, integrasi tiket IT/GA dan kalender nyata. Semuanya dicatat jujur di README sebagai belum ada.

## Fase A1: yang dibangun (2026-12-16)

### Keputusan pelaksana

1. **Persetujuan memakai domain `approvals`** (`Subject::Requisition`). Diperiksa dulu seberapa mengganggu: cukup satu varian enum, empat cabang `match` (tautan keputusan, lampiran API, izin HR, izin penerima lonceng), satu label frontend, dan satu tes yang menghitung jenis. Sebagai gantinya didapat rantai atasan, delegasi, batas waktu, aturan per jenis, Kotak persetujuan, laporan, larangan memutuskan milik sendiri, dan satu permintaan persetujuan per baris (unik). Persetujuan tiruan di `ats` akan menduplikasi semua itu. Perpindahan status tetap milik `ats`.
   Aturan bawaan jenis baru sama dengan jenis lain: satu tingkat (atasan pengaju; tanpa atasan yang punya akun, giliran HR). Pemegang `ats.manage` dapat memutuskan giliran mana pun. Tenant dapat menambah giliran HR/Finance di Kotak persetujuan.
2. **Peran bawaan.** `hr_manager`: `ats.request`, `ats.recruit`, `ats.manage`. `hr_officer`: `ats.request`, `ats.recruit` (usul rencana hanya `ats.recruit`; `ats.request` ditambahkan karena panduan recruiter di README Task 008 dimulai dari membuat requisition, dan tanpa itu staf HR tidak bisa membuatnya). `employee`: tidak ada; manajer lini diberi `ats.request` per orang, karena tidak semua karyawan boleh mengusulkan penambahan orang. `ats.evaluate` dan `onboarding.work` tidak ada di peran mana pun (diberikan per orang saat A2/A4).
3. **`ats.manage` dan `ats.recruit` berlaku seluruh perusahaan** (`company_wide`): requisition dan kandidat tidak terikat cabang, jadi orang yang dibatasi ke sebagian cabang tidak memegangnya. `ats.request` (miliknya sendiri) dan `ats.evaluate` (yang ditugaskan) tidak.
4. **Kendali jumlah: hanya turun.** Sesudah disetujui, jumlah tidak bisa dinaikkan (itu akan melewati persetujuan, termasuk oleh HR atas permintaannya sendiri); tambahan orang memakai permintaan baru. Turun tidak boleh di bawah `hired_count`.
5. **Siapa melakukan apa.** Buat, ubah, ajukan, dan batalkan: pengaju (`ats.request`). Buka, tahan, lanjutkan, tutup: `ats.recruit` atau `ats.manage`. Ubah jumlah: `ats.manage`. Pengaju lain mendapat `404`; yang boleh melihat tetapi bukan pengaju mendapat `403` saat mengubah.
6. **Idempotensi.** Formulir buat membawa `client_key` (unik per tenant dan pengaju). Tindakan lain yang diulang pada status yang sudah tercapai tidak menulis apa pun; keputusan kedua ditolak oleh `approvals`.
7. **API bearer.** Tidak ada rute bearer di A1. `GET /api/v1/hrms/approvals` menyaring `requisition`, karena tidak ada rute untuk menjawabnya.
8. **Nomor** diberikan saat draf dibuat, di bawah kunci penasihat per tenant dan tahun. Baris tidak pernah dihapus, jadi nomor berurutan tanpa celah; draf yang dibatalkan tetap memegang nomornya.
9. Departemen dibaca dari `organization` untuk validasi; posisi berupa teks bebas karena "posisi baru" belum ada di daftar jabatan.

### Penyimpangan dari rencana

- Domain `approvals` juga berubah di luar varian baru: deskripsi Kotak persetujuan menyebut permintaan tenaga kerja, tombol simpan aturan boleh turun baris (labelnya meluber), dan pilihan "setujui otomatis" disaring per jenis.
- `PUT` (bukan `POST`) untuk `/ats/requisition-decisions/{id}`, mengikuti komponen keputusan bersama (`useDecision`) yang dipakai Kotak persetujuan.
- Port `Clock` tidak dibuat: tanggal lewat `tenancy::today()` dan tes memakai jam yang digeser, seperti domain lain.
- Label frontend ada di `schemas/labels.ts`, bukan `labels.ts` di akar domain (aturan arsitektur frontend).
- `register_hire` sudah ada di layanan (belum punya rute) agar kendali jumlah dan status terpenuhi dapat diuji; konversi A4 memanggilnya.
- Pemberian izin ke tenant yang sudah ada memakai migrasi kedua, `2026_12_16_140100_grant_ats_permissions`.

### Belum dikerjakan di A1

- Lonceng kepada pengaju saat permintaannya diputuskan.
- Aturan "setujui otomatis saat lewat batas waktu" tidak tersedia untuk requisition: tidak ada job yang menerapkan hasilnya, jadi pilihan itu ditolak server dan tidak ditawarkan di layar. Reimbursement dan kasbon masih menawarkannya walau sama tidak diterapkan (bawaan lama, di luar A1).
- Permintaan pengaju yang sudah keluar tidak ditutup otomatis; HR menolaknya dari Kotak persetujuan.

## Fase A2a: yang dibangun (2026-12-16)

Kandidat, persetujuan data, CV, dan impor (`/ats/candidates`, `/ats/candidate-imports`), seluruhnya untuk `ats.recruit`. Panduan pemakaian ada di README Task 008.

### Keputusan pelaksana

1. **Hash pencarian berkunci per tenant.** `HMAC-SHA256(APP_KEY, "ats-candidate-{email|phone}:{tenant_id}:{nilai ternormalisasi}")`, pola yang sama dengan NIK karyawan. SHA-256 polos atas nomor telepon bisa ditebak dengan mencoba semua nomor bila database bocor; kunci aplikasi membuatnya tidak bisa. Pencarian mencoba kunci sekarang dan `APP_PREVIOUS_KEYS`; tulisan baru memakai kunci sekarang.
2. **Persetujuan wajib** saat kandidat dibuat dan saat impor (tidak ada kandidat tanpa dasar penyimpanan). Persetujuan bertanggal di masa depan atau sudah lebih dari 12 bulan ditolak. Formulir diunggah mewajibkan berkas bukti, sehingga tidak bisa dipakai sebagai cara untuk seluruh berkas impor.
3. **Duplikat ditolak secara bawaan**, dengan tautan ke catatan yang ada. Recruiter boleh menyimpan terpisah (`allow_duplicate`) karena dua orang bisa berbagi telepon; penggabungan kemudian dilakukan dari halaman kandidat. Penggabungan hanya untuk catatan yang benar-benar berbagi email, telepon, atau nama + tanggal lahir; catatan `Diterima` tidak bisa dilebur.
4. **Catatan yang dilebur menjadi nisan kosong** (`status = anonymized`, `merged_into_id`): nama, kontak, hash, tanggal lahir, catatan, CV, dan kunci formulir dikosongkan; alamat lamanya mengarahkan ke catatan yang dipertahankan. Persetujuan dipindahkan; CV dipakai bila yang dipertahankan belum punya.
5. **Kontak hanya di halaman rincian.** Daftar tidak membawa email atau telepon; membuka rincian diaudit (`ats.candidate_viewed`), begitu pula unduhan CV dan bukti. Ketiganya tampil di Akses data rahasia sebagai `Kandidat #<id>`.
6. **Pencarian lewat `POST`** agar email atau nomor tidak masuk alamat dan log permintaan. Isian formulir kandidat yang ditolak tidak disimpan ke sesi (`dont_flash`; sesi menyimpan old input dalam teks polos).
7. **Berkas tidak dipercaya.** Jenis dinilai dari isi (PDF, DOCX tanpa makro, PNG, JPEG); nama unduhan dibersihkan dan ekstensinya diambil dari isi. Nama yang diawali `=`, `+`, `-`, atau `@` ditolak agar tidak menjadi rumus saat kelak diekspor.
8. **Impor semua-atau-tidak.** Satu galat membatalkan semuanya; duplikat (dengan catatan yang ada atau dengan baris lain) dilewati, tidak diimpor dan tidak menimpa. Satu entri audit `ats.candidates_imported` (hitungan dan id) dan satu event per kandidat.

### Penyimpangan dari rencana

- Kolom tambahan: `cv_mime`, `merged_into_id`, `created_by_sub` (kunci formulir unik per pengirim), serta `evidence_mime` dan `evidence_sha256` di `ats_consents`.
- Rute CV, persetujuan, talent pool, dan penggabungan adalah sub-sumber daya tersendiri (konvensi handler).
- Aturan arsitektur menuntut repositori nama akun: `CandidateRepository::account_names` membaca akun pusat untuk menampilkan siapa yang mencatat persetujuan.

### Belum dikerjakan di A2a

- Tindakan mengubah status kandidat (menunggu pipeline A2b) dan `closed_on` belum pernah diisi.
- Pencabutan persetujuan dan permintaan penghapusan; job retensi (A5).
- Berkas vault dari transaksi yang dibatalkan setelah berkas ditulis tidak dibersihkan otomatis.

## Fase A2b: yang dibangun (2026-12-16)

Pipeline per permintaan (`/ats/pipelines/{requisition}`), rincian lamaran (`/ats/applications/{application}`), Wawancara saya (`/ats/my-interviews`), dan talent pool (`/ats/talent-pool`). Panduan pemakaian ada di README Task 008.

### Keputusan pelaksana

1. **Tahap.** Delapan tahap bawaan disalin saat permintaan dibuka. Permintaan yang sudah dibuka sebelum migrasi A2b mendapatkannya dari migrasi yang sama, hanya bila belum punya tahap. Tahap Hired dan Rejected selalu di akhir, boleh diganti nama, tidak boleh dihapus. Paling banyak 20 tahap. Tahap yang berisi kartu (selain yang mundur) tidak dihapus; kartu mundur pindah ke tahap pertama. Tahap diatur selama permintaan dibuka atau ditahan.
2. **Status permintaan menentukan tindakan.** Dibuka: memasukkan, memindahkan, menjadwalkan. Ditahan: tidak ada kartu yang bergerak. Terpenuhi atau ditutup: hanya Tolak dan Mundur. Penilaian atas wawancara yang sudah dijadwalkan tetap diterima di status apa pun.
3. **Perpindahan bersamaan.** Tiap lamaran punya `version`; kiriman dengan versi lama ditolak dengan pesan. Orang yang sama mengirim tujuan yang sama dua kali dianggap satu. Semua perubahan pipeline memegang kunci kandidat per tenant lalu kunci permintaan.
4. **Terpilih (tahap Hired).** Batasnya `headcount`, dihitung dari lamaran di tahap Hired. Kandidat tetap `Aktif` sampai konversi (A4). Jumlah permintaan tidak bisa dikurangi di bawah yang ada di tahap Hired. Lamaran yang sudah menjadi karyawan (kandidat `Diterima`) tidak bisa dipindahkan, ditolak, atau dicatat mundur.
5. **Status kandidat dan jam retensi.** `Aktif` selama ada lamaran berproses atau terpilih; selain itu mengikuti lamaran yang berakhir paling akhir (`Ditolak` atau `Mundur`). `closed_on` diisi pada hari pertama berhenti dipertimbangkan dan dikosongkan saat dilamarkan lagi. Penggabungan memakai tanggal yang lebih akhir.
6. **Penggabungan kandidat.** Lamaran pindah beserta riwayat, wawancara, dan skor. Dua lamaran pada permintaan yang sama disatukan: posisi yang lebih jauh menang (terpilih, lalu berproses, lalu berakhir; di antara yang setara, tahap yang lebih lanjut), semua wawancara dan skor tetap ada, riwayat mendapat baris `Digabung`, dan layar menyebut jumlah lowongan yang disatukan.
7. **Skor.** Kriteria ditetapkan per wawancara (1 sampai 10, bobot 1 sampai 100). Total adalah rata-rata berbobot skor 1 sampai 5 dalam skala 100, setengah dibulatkan ke atas. Siapa pun yang mewawancarai, recruiter juga, baru melihat skor orang lain setelah menyerahkan miliknya untuk setiap wawancara (yang tidak dibatalkan) pada lamaran itu. Scorecard diserahkan sekali dan tidak bisa diubah. Pewawancara tanpa `ats.evaluate` tetap tertahan sampai diberi izin. Selama tertahan, ia juga tidak diberi tahu siapa yang sudah menilai, sehingga tombol batalkan tidak tampil baginya bila sudah ada scorecard.
8. **Akses evaluator.** Hanya lamaran tempat ia ditugaskan pada wawancara yang tidak dibatalkan; selain itu `404`. Tanpa `ats.recruit` maupun `ats.evaluate`: `403`. Yang dikirim kepadanya: nama kandidat, posisi, tahap, wawancara, skor yang boleh dilihat, dan riwayat tanpa pelaku dan alasan. Tanpa kontak, sumber, CV, atau id kandidat.
9. **Wawancara.** Jam ditulis menurut zona tenant dan disimpan UTC; `.ics` ditulis dalam UTC dengan escape dan pelipatan baris RFC 5545, tanpa alamat peserta. Tanggal yang sudah lewat diterima (mencatat wawancara yang sudah berlangsung). Ubah jadwal berarti batalkan lalu buat baru; wawancara yang sudah dinilai tidak bisa dibatalkan. Lonceng dibunyikan sekali per pewawancara per wawancara, dengan tautan hanya bila ia boleh menilai. Judul lonceng memuat nama kandidat, dan ikut terkirim lewat surel hanya bila penerima menyalakan surel untuk golongan notifikasi itu.
10. **Data pribadi.** Alasan perpindahan dan catatan scorecard terenkripsi. Audit dan outbox hanya berisi id. Isian `reason` dan `note` tidak disimpan ke sesi saat formulir ditolak (`dont_flash` berlaku untuk semua formulir dengan nama itu).

### Penyimpangan dari rencana

- `ats_scorecards` menyimpan `scores` (kriteria beserta nilainya) dan `total`; kriteria wawancara disimpan di `ats_interviews`. Kolom tambahan: `version` dan `changed_at` di lamaran, `event` di riwayat, `cancelled_at`, `client_key`, `created_by_sub`, `criteria` di wawancara.
- "Permintaan ditahan atau ditutup menolak lamaran dan perpindahan": permintaan terpenuhi dan ditutup masih menerima Tolak dan Mundur. Tanpa itu sisa kandidat tidak bisa ditutup dan jam retensinya (§6a butir 4) tidak pernah berjalan.
- Papan dipindahkan lewat menu kartu saja; tidak ada seret-lepas.
- `AppLayout` mendapat `also` pada butir menu, agar halaman pipeline dan lamaran menandai menu yang benar.

### Belum dikerjakan di A2b

- Menutup atau memenuhi permintaan tidak menutup lamaran yang masih berjalan secara otomatis; recruiter menolaknya satu per satu.
- Pewawancara tidak bisa membuka CV (CV memuat kontak). Bila diperlukan, harus ada versi CV tanpa kontak atau keputusan lain soal akses.
- Ubah jadwal wawancara, pengingat scorecard yang belum diisi, dan sinkronisasi kalender.
- Pilihan "Masukkan kandidat" di papan berisi paling banyak 500 kandidat terbaru yang memenuhi syarat; yang lain dilamarkan dari halaman kandidat atau talent pool.
- Retensi dan penghapusan skor/alasan kandidat yang sudah lewat masa simpan (A5).

## Fase A3: yang dibangun (2026-12-16)

Kartu **Offer** di halaman lamaran (`/ats/applications/{application}`), keputusan kedua di Kotak persetujuan, surat PDF, dan `ats:offers-due`. Panduan pemakaian ada di README Task 008.

### Keputusan pelaksana

1. **Status.** `draft`, `pending_approval`, `approved`, `sent`, `accepted`, `declined`, `expired`, `withdrawn`, `no_response`. Yang dianggap masih berlaku: `draft`, `pending_approval`, `approved`, `sent`, `accepted`; indeks unik parsial menjamin paling banyak satu per lamaran.
2. **Versi.** Draf yang belum pernah diajukan diubah di tempat. Apa pun yang sudah diajukan, disetujui, atau dikirim menjadi versi baru; versi lama `withdrawn` dengan alasan "Diganti versi N". Offer yang ditolak penyetuju kembali `draft` dengan catatan penolakan dan tidak bisa diajukan lagi tanpa diubah; mengubahnya membuat versi baru, sehingga angka yang ditolak tetap tercatat. Isi yang sama tidak menulis apa pun.
3. **Persetujuan kedua.** Hanya bila gaji lebih besar dari `salary_max` (sama dengan maksimum tidak perlu). `Subject::Offer` memakai aturan rantai dan batas waktu `requisition` (tidak diatur sendiri dan tidak muncul di daftar aturan), dimulai dari atasan pengaju permintaan. Pengaju offer tidak bisa memutuskannya; bila ia sendiri penyetujunya, giliran pindah ke HR. Tanpa setujui-otomatis, tidak ada di API bearer. Judul dan rincian persetujuan (juga loncengnya) memuat nama kandidat dan gaji, karena penyetuju perlu memutuskannya.
4. **Kursi.** Terpakai = `hired_count` ditambah offer `accepted` pada lamaran yang belum menjadi karyawan. Kirim dan terima ditolak bila terpakai sudah sama dengan `headcount`; peringatan bila terpakai ditambah yang menunggu jawaban sudah mencapainya. Jumlah permintaan tidak bisa dikurangi di bawah gabungan yang ada di tahap Hired dan yang sudah menerima offer. Memindahkan ke tahap Hired tetap hanya menghitung tahap Hired.
5. **Jawaban.** `declined` dan `no_response` wajib alasan; alasan penarikan boleh kosong. `accepted` ditolak bila sudah lewat `expires_on` (walau job belum berjalan), bila permintaan ditutup atau dibatalkan, atau bila kursi habis. Permintaan yang ditahan atau terpenuhi masih boleh mencatatnya (yang terpenuhi akan kena batas kursi). Menerima tidak memindahkan lamaran.
6. **Akhir lamaran.** Menolak atau mencatat mundur lamaran menarik offer yang berlaku, termasuk persetujuan yang sedang menunggu. Penggabungan kandidat memindahkan semua versi, memberi nomor sesudah yang dipertahankan, dan bila keduanya punya offer berlaku yang lebih jauh menang (`accepted`, `sent`, `approved`, `pending_approval`, `draft`; seri: yang lebih baru). Menutup permintaan tidak menarik offer secara otomatis.
7. **Surat.** Templat surat apa pun dari Templat dokumen bisa dipakai; isian `full_name`, `job_title`, `start_date`, `salary` ("Rp 6.000.000"), dan `offer_expires_on`. Templat yang meminta `nik` atau `end_date` ditolak dengan menyebut namanya, saat membuat, mengubah, dan mengirim. Isi dibekukan dan dienkripsi saat dikirim; PDF dibuat saat diunduh (tidak disimpan sebagai berkas), bernama `surat-penawaran-{REQ}-v{n}.pdf`, dan diberi keterangan SIMULASI. Versi terkirim yang sudah ditarik atau kedaluwarsa tetap bisa diunduh.
8. **Penjadwal.** `ats:offers-due` berjalan pukul 17.30 UTC (00.30 WIB), per tenant menurut tanggal zona perusahaan. Offer berlaku sampai akhir `expires_on`. Pengingat lonceng sekali, 2 hari sebelumnya atau kurang, kepada pengirim; judulnya memuat nama kandidat tanpa gaji.
9. **Akses.** Tindakan offer menerima `ats.recruit` atau `ats.manage`. Kartunya ada di halaman lamaran yang aturan bukanya tidak berubah (recruiter, atau pewawancara yang ditugaskan), dan datanya hanya dikirim kepada recruiter dan `ats.manage`. Pemegang `ats.manage` tanpa `ats.recruit` memutuskan dari Kotak persetujuan.
10. **Data pribadi.** Audit dan outbox hanya berisi id, versi, dan status. `salary` tidak disimpan ke sesi saat formulir ditolak (`dont_flash`). Surat dan alasan terenkripsi; kolom gaji mengikuti konvensi gaji di `payroll`.

### Penyimpangan dari rencana

- Kolom tambahan `approval_request_id`; `job_title` disimpan per versi.
- Rencana menyebut "lamaran aktif": lamaran di tahap Hired yang belum menjadi karyawan juga dianggap masih berjalan.
- Pengingat yang dikirim tidak menulis baris audit.

### Belum dikerjakan di A3

- Mengirim surel atau tautan jawaban ke kandidat; kandidat tidak punya akun.
- Tanda tangan elektronik tersertifikasi: penyedia masih `simulasi`.
- Anonimisasi surat, alasan, dan catatan persetujuan setelah masa simpan (A5).
- Menarik offer otomatis saat permintaan ditutup.
- Konversi menjadi karyawan (A4).


## Fase A4: yang dibangun (2026-12-17)

Tombol **Jadikan karyawan** di halaman lamaran (`/ats/applications/{application}/conversion`), papan kesiapan `/ats/onboarding`, halaman per karyawan baru, `/ats/onboarding-tasks`, templat `/ats/onboarding-templates`, dan `ats:onboarding-due`. Panduan pemakaian ada di README Task 008.

### Status karyawan sebelum hari pertama

Diperiksa lebih dulu: `Inactive` sudah berarti "karyawan yang ada tetapi sedang tidak aktif" (masuk hitungan dan laporan karyawan), jadi tidak dipakai. Ditambah status baru **`incoming` ("Belum mulai")**, milik domain `employees`:

- Hanya sah dengan tanggal masuk hari ini atau sesudahnya; karyawan yang sudah bekerja tidak bisa dikembalikan ke status ini.
- Menjadi `active` oleh `employees:start` (tiap jam, menurut tanggal zona perusahaan) pada tanggal masuk, atau lebih awal lewat **Aktifkan sekarang** (tanggal masuk menjadi hari ini). Keduanya menulis audit, riwayat, dan event.
- Undangan masuk baru bisa dikirim mulai 7 hari sebelum tanggal masuk.
- `organization::Person` mendapat `incoming` dan `here()` (bekerja sekarang = belum keluar dan bukan `incoming`).

Kueri yang diperiksa dan **mengecualikan** `incoming`:

| Domain | Yang dikecualikan |
|---|---|
| employees | hitungan "semua", pemeriksaan data hilang (pengawasan), laporan turnover, rekonsiliasi "belum tertaut", pencarian atasan untuk pengingat dan laporan perhatian, undangan sebelum H-7 |
| organization | penyetuju delegasi, rute garis atasan, audiens pengumuman dan cabang, angka ringkasan dan laporan organisasi |
| approvals | penyetuju, kepala departemen, akun penyetuju, laporan persetujuan |
| leave | akrual saldo, cuti bersama (hari sebelum tanggal masuk), laporan cuti, kalender tim, daftar pilihan |
| attendance | punch mesin dan kiosk, tinjauan pengajuan, peringatan, tukar shift, "diri sendiri" di roster |
| payroll, overtime, cash_advance, reimbursement, analytics, ats | dasar akrual upah dipercepat, daftar pilihan karyawan, pengajuan klaim, "sudah ada karyawan" di Mulai di sini, pewawancara |

Sengaja **tetap menyertakan** `incoming`, karena HR menyiapkan hari pertamanya: perencanaan roster dan penugasan, lokasi absen, wajah, garis atasan yang akan berlaku, struktur organisasi, cakupan kehadiran (memakai tanggal), gaji pokok dan simulasi payroll (berbasis tanggal, prorata), BPJS/PPh, penautan akun, dan pemeriksaan duplikat.

### Keputusan pelaksana

1. **Syarat konversi.** Lamaran di tahap Hired, kandidat belum menjadi karyawan lewat lamaran lain, persetujuan data berlaku, permintaan disetujui/dibuka/ditahan/ditutup (bukan ditolak, dibatalkan, atau belum disetujui), dan masih ada kursi termasuk yang dipegang offer `accepted` lain. Tanpa offer diterima boleh, dengan penegasan. Kursi diperiksa lebih dulu daripada penegasan.
2. **Satu kali.** Konversi terkunci pada kandidat dan permintaan; dikirim dua kali mengembalikan hasil yang pertama. Semuanya satu transaksi: penolakan di tengah jalan tidak meninggalkan apa pun.
3. **Duplikat** dicocokkan menurut NIK, lalu email, lalu telepon (ternormalisasi). Bila ada yang masih bekerja, data baru ditolak. Bila semuanya sudah keluar, data baru butuh penegasan. **Tautkan** hanya ke data yang cocok menurut email atau telepon, dan tidak pernah menimpa isinya; bekas karyawan mendapat tugas "Aktifkan kembali data karyawan lama" (dipekerjakan kembali tetap lewat halaman karyawan).
4. **Validasi karyawan** sama persis dengan formulir karyawan; tidak dilonggarkan. NIK hanya diminta dari pemegang `employees.sensitive`.
5. **Izin.** Halaman dan tindakan butuh `ats.manage`; membuat data baru butuh juga `employees.create`, menautkan `employees.view`, mengundang `employees.invite`.
6. **Gaji.** Ditulis lewat antarmuka `payroll` hanya bila pelaku berizin `payroll.manage` dan menegaskannya; selain itu menjadi tugas HR "Masukkan gaji karyawan baru ke payroll" berisi angkanya.
7. **Data kandidat setelah konversi.** Kontak, hash, tanggal lahir, dan catatan dihapus dari rekrutmen; nama, tahap, sumber, dan tanggal tinggal. Lamaran lain yang masih berjalan dicatat mundur dengan alasan "Sudah diterima di lowongan lain".
8. **CV** dipindahkan ke dokumen karyawan (jenis baru "Daftar riwayat hidup") bila HR memilih dan berizin `employees.sensitive`. Selain itu CV (dan bukti persetujuan) **tetap tersimpan di rekrutmen sampai masa simpan habis**, dihitung dari tanggal konversi, lalu dihapus `ats:retention` (§6a butir 4). *Dikoreksi di A5: versi A4 menghapusnya saat konversi.*
9. **Kursi terisi** dihitung saat konversi. Permintaan yang ditahan menjadi terpenuhi bila penuh; yang ditutup tetap ditutup. Kursi dibuka lagi sekali per konversi bila karyawannya dihapus atau diberhentikan sebelum mulai, atau diakhiri dengan penanda HR "Tidak pernah masuk kerja" (pemutusan/pengunduran diri, berlaku saat perubahan diterapkan, juga bagi yang sudah diaktifkan otomatis).
10. **Templat** satu per departemen ditambah satu "umum"; departemen karyawan (atau permintaan) menentukan, lalu umum, lalu bawaan (6 tugas). Mengubah templat tidak menyentuh tugas yang sudah dibuat. Tenggat -90 sampai +365 hari dari tanggal mulai, paling banyak 50 tugas, prasyarat tidak boleh melingkar.
11. **Pemilik tugas.** Karyawan baru: tugasnya sendiri. Atasan: kepala departemen, selain itu pengaju permintaan. HR: pemilik di templat, selain itu yang mengonversi. IT/GA: pemilik di templat; bila tidak ada, menunggu diberikan. HR/IT/GA hanya untuk pemegang `onboarding.work` atau `ats.manage`. Pemegang `ats.manage` melihat dan bisa menyelesaikan semua tugas, termasuk milik karyawan yang belum bisa masuk.
12. **Siapa melihat apa.** Pemilik tugas hanya melihat tugasnya di **Tugas onboarding** (menu ada untuk semua karyawan, karena karyawan baru dan atasan juga pemilik); nomor tugas orang lain menjawab 404. Jumlah gaji hanya dikirim kepada `ats.manage`/`payroll.manage`.
13. **Bukti** PDF/PNG/JPG sampai 5 MB, jenis dibaca dari isi, disimpan di vault terenkripsi; setiap unduhan diaudit. Catatan sampai 500 karakter, terenkripsi.
14. **Pengingat.** `ats:onboarding-due` pukul 07.15 WIB: lonceng ke pemilik sehari sebelum tenggat (sekali); setelah lewat, pemilik dan pemegang `ats.manage` diberi tahu (sekali). Tidak mengejar karyawan yang sudah keluar.

### Penyimpangan dari rencana

- Rencana menyebut karyawan "draf"; yang dipakai status `incoming` di atas.

### Belum dikerjakan di A4

- Integrasi tiket IT/GA, penyediaan email atau perangkat otomatis.
- Mengubah judul, tenggat, atau prasyarat satu tugas yang sudah dibuat; menambah tugas lepas; membuka lagi tugas yang sudah selesai.
- Membatalkan konversi (kandidat batal hadir): HR menghentikan hubungan kerja atau menghapus data karyawan di halaman karyawan.
- Laporan onboarding terlambat dan ekspor (A5).

## Fase A5: yang dibangun (2026-12-17)

Halaman **Laporan rekrutmen** (`/ats/reports`) dan **Retensi data kandidat** (`/ats/retention-settings`); kartu **Penyimpanan data** dan **CV tanpa kontak** di halaman kandidat; kartu **Publikasi lowongan** dan **Lamaran yang masih berjalan** di halaman permintaan; **Ubah jadwal** wawancara; perintah `ats:retention` (01.00 WIB) dan `ats:scorecards-due` (08.00 WIB); jawaban offer dari webhook penyedia tanda tangan. Migrasi `2026_12_17_150000_create_ats_reporting_and_retention`. Panduan pemakaian ada di README Task 008.

### Arti angka di laporan

Periode bawaan 12 bulan terakhir, menurut tanggal zona perusahaan.

| Tabel | Yang dihitung |
|---|---|
| Corong dan drop-off | Lamaran yang masuk pada periode. Tahap bernama sama di permintaan berbeda disatukan. Tahap penolakan bukan langkah: yang ditolak berakhir di tahap sebelumnya. Drop-off = (ditolak + mundur) / yang sampai, dicatat pada tahap terakhirnya |
| Waktu merekrut | Konversi pada periode: rata-rata hari sejak permintaan dibuka dan sejak melamar sampai konversi |
| Sumber kandidat | Lamaran pada periode, yang menjadi karyawan, persentasenya, biaya yang tanggalnya pada periode, dan biaya per karyawan (kosong bila tidak ada biaya atau tidak ada yang diterima) |
| Umur pipeline / permintaan | Keadaan sekarang: hari sejak lamaran aktif terakhir pindah tahap; hari sejak permintaan yang dibuka/ditahan dibuka |
| Offer | Versi terakhir yang terkirim per lamaran, pada periode. Penerimaan = diterima / (diterima + ditolak + kedaluwarsa + tidak dijawab) |
| Onboarding | Tugas yang belum selesai dan yang terlambat per kelompok (sekarang). Kesiapan hari pertama: karyawan yang mulai sejak awal periode; "siap" = tidak ada tugas bertenggat sampai hari pertama yang belum selesai |

Izin: `ats.manage` melihat semua; `ats.recruit` hanya corong dan biaya per sumber (mencatat dan menghapusnya). CSV memakai `safe_cell`, setiap unduhan diaudit (`ats.report_exported`), dan tidak memuat nama kandidat atau karyawan.

### Keputusan pelaksana

1. **Masa simpan 1 sampai 12 bulan**, bawaan 12, mode bawaan *anonimkan*. Atasnya dibatasi 12 karena teks persetujuan menjanjikan paling lama itu. Menurunkan angka atau memilih *hapus* meminta penegasan.
2. **Teks persetujuan menjadi `kandidat-v2`** ("paling lama 12 bulan setelah proses berakhir"). Persetujuan `kandidat-v1` hanya menjanjikan 12 bulan sejak diperoleh, jadi catatan itu tidak disimpan lebih lama daripada masa berlaku persetujuannya.
3. **Hitungan.** Masa simpan mulai dari yang lebih baru antara hari proses berakhir (atau hari dicatat bila tidak pernah diproses) dan persetujuan terakhir yang tidak dicabut. Dibuang hanya bila hari ini *sesudah* hari terakhirnya. Selama ada lamaran berjalan tidak pernah jatuh tempo (kecuali kandidat yang sudah dipekerjakan).
4. **Yang dibuang** (semua mode): CV, CV tanpa kontak, bukti persetujuan, alasan dan catatan lamaran, penilaian, surat dan gaji offer, teks di persetujuan offer, serta lonceng yang memuat nama atau gaji. *Anonimkan* menyisakan tahap, sumber, dan tanggal; *hapus* membuang barisnya, termasuk catatan yang dulu dilebur. Catatan permintaan kandidat tetap ada. Kandidat yang dipekerjakan tidak pernah dihapus: nama, tahap, sumber, dan tanggal tinggal.
5. **Aman diulang.** Tiap catatan diperiksa ulang di bawah kunci; berkas dihapus sebelum barisnya, sehingga kegagalan dicoba lagi pada jalannya berikutnya. Satu catatan yang gagal tidak menghentikan yang lain. Catatan yang sudah dianonimkan tidak punya halaman (404) dan di papan tampil "Data dihapus" tanpa tautan.
6. **Permintaan kandidat** dicatat `ats.recruit`: persetujuan langsung tidak berlaku, lamaran berjalan diakhiri, wawancara dan offer yang hidup dibatalkan, keluar dari talent pool; datanya dibuang pada jalannya retensi berikutnya. Salah catat bisa dibatalkan sebelum dijalankan (yang sudah diakhiri tetap berakhir). Persetujuan baru bertanggal sesudah permintaan menggantikannya.
7. **CV kandidat yang dipekerjakan** disimpan sampai masa simpan habis kecuali dipindahkan menjadi dokumen karyawan (mengoreksi A4 butir 8).
8. **CV tanpa kontak** adalah unggahan terpisah dan opsional; recruiter dan pewawancara yang ditugaskan bisa mengunduhnya, setiap unduhan diaudit. Isinya tidak diperiksa aplikasi.
9. **Menutup permintaan** tidak mengakhiri apa pun sendiri. Permintaan yang ditutup, terpenuhi, atau dibatalkan menawarkan **Akhiri semuanya**: lamaran berjalan ditolak, offer ditarik, wawancara mendatang dibatalkan. Tahap Hired dan offer yang sudah diterima tidak disentuh.
10. **Ubah jadwal** ditolak bila sudah ada penilaian, wawancaranya dibatalkan, atau lamarannya berakhir; `.ics` membawa `SEQUENCE` yang naik.
11. **Pengingat scorecard** sekali per pewawancara, lewat lonceng, untuk wawancara hari sebelumnya atau lebih lama yang lamarannya masih berjalan.
12. **Webhook offer** memakai jalur dan tanda tangan webhook dokumen karyawan: `employees` menerima, dan bila tidak ada surat karyawan yang cocok, meneruskannya lewat trait `OtherSignatures` yang diimplementasikan `ats` (didaftarkan di `src/app.rs`). `signed` mencatat diterima, `declined` mencatat ditolak, `viewed` diabaikan; kiriman ulang dikenali dari status offer. Bila diterima tidak mungkin (kursi penuh, persetujuan habis), pengirim offer diberi tahu.

### Penyimpangan dari rencana

- "Menutup permintaan menawarkan penutupan" berupa kartu di halaman permintaan sesudah ditutup, bukan pilihan di dialog tutup. Pembatalan hanya mungkin selama draf atau menunggu, ketika belum ada lamaran.
- Masa simpan dibatasi paling lama 12 bulan (butir 1).

### Belum dikerjakan dan batasannya

- Surel atau berkas yang sudah diunduh dan diteruskan di luar aplikasi, serta salinan di penyedia tanda tangan, tidak terjangkau retensi.
- Lamaran yang dibiarkan berjalan pada permintaan yang macet tidak pernah diakhiri otomatis, sehingga datanya tidak jatuh tempo.
- Penyedia tanda tangan masih simulasi; webhook offer belum diuji terhadap penyedia nyata dan tidak menyimpan id peristiwa.
- Kandidat tidak punya permukaan sendiri: pencabutan dan permintaan hapus selalu dicatat staf.
- Gerbang akhir §7 (`cargo test` penuh dan `npm test`) tidak dijalankan atas permintaan pengguna; hanya tes modul yang diubah.
