# Penerima ADMS (`/iclock`) dan connector lokal (Fase 2)

Lanjutan [impor log mesin](2026-12-15-impor-log-mesin-design.md). Mesin absensi dapat mengirim sendiri
(protokol push ADMS), atau dibaca oleh program di kantor lalu dikirim lewat API bertanda tangan.

## Pendekatan yang dipertimbangkan

1. **Penerima ADMS di dalam HRMS + connector terpisah** (dipilih). Mesin yang mendukung ADMS tidak perlu
   komputer perantara; yang tidak, memakai connector. Keduanya berakhir di `machine_punches::take`.
2. Hanya connector. Tidak ada endpoint tanpa tanda tangan, tetapi tiap kantor butuh komputer menyala.
3. Server ADMS sebagai layanan terpisah. Menambah satu layanan untuk dirawat tanpa manfaat sekarang.

## Penerima ADMS

| Alamat | Guna | Jawaban |
| --- | --- | --- |
| `GET /iclock/cdata` | mesin menyapa | blok `GET OPTION FROM` (stempel, interval, zona waktu) |
| `POST /iclock/cdata?table=ATTLOG` | log absensi, dipisah tab | `OK: <jumlah baris>` |
| `POST /iclock/cdata` tabel lain | data pengguna, sidik jari, foto | `OK`, isinya dibuang |
| `GET /iclock/getrequest` | detak jantung | `C:<id>:<perintah>` atau `OK` |
| `POST /iclock/devicecmd` | hasil perintah | `OK` |

Alamat berakhiran `.aspx` diterima juga. Rute berada di `routes/api.rs` (fungsi `devices`), tanpa sesi,
CSRF, maupun awalan.

- **Basis data per tenant.** Mesin hanya menyebut nomor serinya, jadi basis data pusat menyimpan
  `attendance_devices(serial_number unik, tenant_id, machine_id)`. Pengaturan lain tetap di basis data
  tenant (`attendance_machines`: nomor seri, jaringan yang diizinkan, apakah tombol status dipakai,
  stempel terakhir, PIN tak dikenal).
- **Parser per merek.** `trait MachineProtocolAdapter` memisahkan bentuk kiriman dari aturan absensi.
  Satu implementasi: protokol push ZKTeco (juga dipakai Solution dan sejenisnya).
- **Arah.** Bawaan: diabaikan, arah dibaca dari waktunya (mesin yang tombolnya tidak ditekan selalu
  melapor "masuk"). Bila diaktifkan per mesin: 0 dan 4 masuk, 1 dan 5 pulang, 2 dan 3 (istirahat)
  diabaikan.
- **Waktu.** Jam mesin dibaca sebagai zona lokasi mesin. Jam mesin disetel sekali sehari lewat perintah.
- **Tarik ulang.** Baris ber-PIN tak dikenal tetap dijawab `OK` (agar mesin tidak macet). Setelah PIN
  diisi, HR menekan "Tarik ulang log": stempel dikosongkan dan mesin diberi perintah `CHECK`.

### Keamanan

Protokol ini tidak punya tanda tangan; siapa pun yang tahu nomor seri dan bisa menjangkau server dapat
mengirim baris palsu. Lapisannya:

1. Hanya mesin yang nomor serinya didaftarkan dan belum dicabut.
2. Pembatasan jaringan (IP/CIDR) per mesin, opsional. Tanpa itu layar pengaturan memperingatkan.
3. Batas 240 permintaan/menit per nomor seri dan alamat asal, serta 1.200 per IP; badan paling besar
   2 MB, 200 karakter per baris; hanya tabel `ATTLOG` yang dibaca. Tidak ada batas jumlah baris di
   bawah batas badan: baris yang sudah dijawab `OK` tidak dikirim mesin lagi.
4. Jawaban penolakan sama untuk nomor seri tak dikenal, mesin dicabut, dan jaringan tak diizinkan.
5. Data biometrik tidak diminta (`TransFlag` hanya log absensi) dan bila terkirim tidak disimpan.

Batas yang diketahui: nomor seri hanya bisa dipegang satu tenant, siapa yang lebih dulu mendaftar.
Banyak mesin hanya bisa HTTP biasa, jadi proksi di depan aplikasi harus meneruskan `/iclock/*` tanpa
memaksa HTTPS, dan di produksi alamat yang diisi di mesin harus host `APP_URL`.

## Aturan baru: ketukan masuk tanpa jadwal

Dengan kiriman langsung, tap pagi selalu datang sendirian. Pemberitahuan ke penyetuju untuk **absen
masuk dari mesin tanpa jadwal** kini ditahan 18 jam (batas waktu pulang masih bisa berpasangan). Absen
tetap masuk antrean tinjauan; bila pasangannya datang, ia diterima tanpa pernah mengganggu siapa pun.

## Connector (`crates/attendance-connector`)

Satu binari, anggota workspace terpisah dari aplikasi.

- Sumber: folder berisi ekspor CSV/TXT/DAT, atau basis data SQLite/MySQL/PostgreSQL dengan kueri yang
  ditulis di konfigurasi. Basis data Access (`.mdb`) tidak didukung.
- Penyangga SQLite lokal: unik per (PIN, waktu, arah), sehingga aman dibaca ulang dan tahan putus
  internet.
- Kirim: paling banyak 500 baris ke API bertanda tangan yang sudah ada; gagal jaringan, 429, atau 5xx
  diulang dengan jeda berlipat (1 detik sampai 5 menit). Baris yang ditolak dicoba lagi sekali sehari
  selama masih dalam 62 hari.
- Perintah: `run`, `once`, `status`, `retry`.

## Di luar lingkup

Perintah mesin lain (tambah pengguna, hapus log), protokol "security push" (`/iclock/registry`), dan
pengujian dengan perangkat asli (belum ada perangkatnya).
