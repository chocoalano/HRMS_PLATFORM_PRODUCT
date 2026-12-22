# Mode kiosk bersama dan verifikasi wajah (Fase 4)

Satu tablet di pintu kantor dipakai bergantian oleh banyak karyawan. Kiosk mengenali orangnya dari PIN
atau kode QR di ponselnya, mengambil foto wajah, dan absen tercatat di lokasi kiosk itu. Foto dapat
dicocokkan dengan wajah acuan lewat penyedia pengenalan wajah yang bisa diganti.

Yang dibangun adalah **sisi server** dan pengaturannya. Aplikasi kiosk (layar tablet) belum ada; kontraknya
ada di OpenAPI. Aplikasi ESS menampilkan kode QR pribadi.

## Pendekatan yang dipertimbangkan

1. **Kiosk sebagai perangkat bertoken dengan endpoint sendiri** (dipilih). Kiosk bukan orang: ia tidak
   punya akun SSO. Ia punya token perangkat, terikat ke satu lokasi, dan hanya bisa mengirim absen.
2. Kiosk sebagai akun SSO biasa dengan izin khusus. Menyalahgunakan akun orang untuk perangkat, tanpa
   ikatan ke lokasi, dan token SSO berumur pendek tidak cocok untuk tablet yang menyala berbulan-bulan.
3. Kiosk memakai kunci rahasia bertanda tangan seperti mesin absensi. Cocok untuk program penghubung
   yang membangun badan permintaan sendiri, tidak untuk aplikasi layar sentuh yang mengirim foto.

Pengenalan wajah: **penyedia di balik trait domain, dinilai oleh kebijakan domain** (dipilih), bukan
penyedia yang memutuskan lolos atau tidak. Penyedia hanya memberi skor kemiripan dan hasil liveness;
ambang dan akibatnya milik aturan kita, supaya mengganti penyedia tidak mengubah kebijakan.

## Kiosk

- Tabel `kiosk_devices` (tenant): nama, lokasi, kebijakan wajah, sidik token, terakhir terlihat, diarsipkan.
  Tabel pusat `kiosk_tokens` (sidik token → tenant, kiosk), karena kiosk memanggil tanpa sesi dan
  tenantnya harus ditemukan dari tokennya, seperti nomor seri mesin.
- Token acak 32 bita, awalan `hkd_`, **ditampilkan sekali**. Yang disimpan hanya SHA-256-nya (token ini
  acak panjang, bukan kata sandi). Diganti bila hilang; yang lama langsung mati. Dibandingkan dengan
  waktu tetap lewat pencarian sidik unik.
- Kiosk hanya melayani karyawan yang **ditugaskan ke lokasinya** (penugasan tetap atau fleksibel). Kiosk
  kantor pusat tidak mengabsenkan orang cabang lain.
- Aturan jaringan lokasi (Fase 3) berlaku untuk alamat kiosk: token yang dicuri dan dipakai dari luar
  kantor ikut ditolak atau ditinjau. Radius tidak relevan; titik absennya titik lokasi.
- Batas: 120 panggilan per menit per kiosk, dan 10 percobaan per menit per kiosk dan pengenal.

### Mengenali orang

- **PIN**: PIN mesin karyawan yang sudah ada (tab Mesin). Cocok persis; kecocokan angka tanpa nol di
  depan yang dipakai impor mesin tidak berlaku di sini.
- **QR**: kode berumur 60 detik, dibuat aplikasi ESS dari `GET /attendance/kiosk-code`. Isinya dienkripsi
  dengan kunci aplikasi (tidak bisa dipalsukan atau dibaca), memuat tenant, karyawan, dan kedaluwarsa.
  Tangkapan layar yang diteruskan ke teman berlaku semenit, dan wajah tetap diperiksa.
- Salah PIN atau kode dijawab sama, tanpa menyebut mana yang salah.

### Absen

- Arah boleh dikirim (`in`/`out`). Bila tidak, server memutuskan: ada sesi terbuka maka pulang, selain
  itu masuk. Jam resmi tetap jam server.
- Pakai jalur yang sama dengan absen browser, termasuk jadwal, "terlalu awal", dan absen ganda. Tiga hal
  berbeda: lokasinya lokasi kiosk, sumbernya `kiosk`, dan ada bukti wajah.
- Foto wajah disimpan seperti selfie (tersegel, dihapus setelah 90 hari). Absen ini mengikuti kunci
  idempotensi seperti API lain.

## Verifikasi wajah

`trait BiometricVerificationProvider` di domain: `enroll(foto) -> FaceReference` dan
`check(foto, acuan?) -> FaceCheck { liveness, similarity }`. Domain memutuskan:

| Hasil | Akibat |
|---|---|
| Wajah tidak terbaca di foto | **Ditolak**, tidak dicatat; ulangi |
| Cocok (skor ≥ 0,80) dan hidup | Dicatat, tidak perlu tinjauan |
| Skor di bawah ambang | Dicatat, **menunggu tinjauan** ("wajah tidak cocok") |
| Terdeteksi foto/layar (spoof) | Dicatat, menunggu tinjauan |
| Karyawan belum punya wajah acuan | Dicatat, menunggu tinjauan |
| Penyedia tidak bisa dihubungi | Dicatat, menunggu tinjauan |

Ketidakcocokan tidak ditolak: yang ditolak tidak meninggalkan jejak, padahal itulah yang dicari HR
(titip absen). Tinjauan melihat foto, skor, dan alasannya.

Kebijakan per kiosk: **Hanya foto** (bukti saja, bawaan) atau **Cocokkan wajah**. Yang kedua memerlukan
penyedia yang menyala.

### Penyedia

Dipilih lewat `BIOMETRIC_PROVIDER`:

- `none` (bawaan): tidak ada. Kiosk "Cocokkan wajah" tidak bisa dibuat, wajah acuan tidak bisa didaftarkan.
- `stub`: tiruan lokal untuk pengembangan dan tes. Kemiripan 1,0 bila foto sama persis, selain itu 0;
  foto berawalan `SPOOF` dibaca sebagai spoof, `NOFACE` sebagai tanpa wajah. **Menolak menyala di
  produksi**, karena tidak mengenali wajah sama sekali.
- `http`: penyedia luar lewat dua panggilan JSON, `POST {url}/enroll` dan `POST {url}/verify`, dengan
  `Authorization: Bearer {key}`. Kontraknya ditulis di dokumen operasional; penyedia nyata perlu
  pembungkus tipis sesuai kontrak itu.

ONNX lokal dan pgvector **tidak dibangun**. Strukturnya siap: `FaceReference` bertipe `Embedding`
(vektor) atau `Handle` (rujukan di penyedia luar), dan adapter baru cukup mengimplementasikan trait.
pgvector hanya dibutuhkan bila wajah dicari di antara banyak orang (1:N); di sini wajah selalu
dibandingkan dengan satu acuan yang sudah dipilih PIN atau QR (1:1), jadi tidak perlu.

### Wajah acuan

- Didaftarkan HR (izin kelola absensi seluruh perusahaan) dari foto, **dengan centang persetujuan
  karyawan**; persetujuan dan pelakunya masuk jejak audit. Data biometrik adalah data pribadi
  sensitif menurut UU PDP.
- Yang disimpan hanya acuan (tabel `face_references`, kolom terenkripsi dengan kunci aplikasi), bukan
  foto pendaftaran. Mengganti mengganti yang lama; menghapus menghapus acuan seketika.
- Tidak dihapus otomatis saat karyawan berhenti (belum ada); dihapus lewat tombol. Dicatat sebagai batas.

## Yang tidak dikerjakan

Aplikasi layar kiosk; pencarian wajah 1:N tanpa PIN; model ONNX; pgvector; hapus acuan otomatis saat
berhenti; pemeriksaan liveness sungguhan (hanya yang dilaporkan penyedia).

## Yang berubah saat dibangun

- Penyedia `stub` membandingkan vektornya dengan toleransi, bukan sama persis: angka desimal yang
  ditulis lalu dibaca lagi dari basis data bisa berbeda di digit terakhir.
- Absen kiosk dari luar daftar jaringan tidak meminta alasan (kiosk tidak punya siapa untuk ditanyai):
  ia dicatat dan menunggu tinjauan. Aturan "tolak" tetap menolak.
- Rute kiosk (`/api/v1/hrms/kiosk`, `/kiosk/punches`) tidak lewat `resolve_bearer_workspace`; tokennya
  memilih tenant. `routes_tests.rs` mendaftarkannya sebagai pengecualian yang tetap wajib `Throttle`.
- Tanpa `direction`, ketukan dalam 3 menit sejak absen terakhir orang itu (dari mana pun) dianggap
  ketukan yang sama: server menjawab dengan absen yang sudah ada dan tidak mencatat apa pun. Tanpa ini
  ketukan kedua langsung dibaca pulang (atau masuk lagi sesudah pulang).
