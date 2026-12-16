# Whitelist IP dan validasi Wi-Fi (Fase 3)

Absen dari browser dan aplikasi dapat dibatasi ke jaringan kantor, di samping radius GPS. Mesin
absensi dan impor log tidak terpengaruh.

## Pendekatan yang dipertimbangkan

1. **Aturan jaringan di use case absen** (dipilih). Aturan mana yang berlaku baru diketahui setelah
   lokasi ditentukan dari posisi dan penugasan.
2. Middleware HTTP yang menolak IP di luar daftar. Middleware tidak tahu lokasinya, tidak bisa
   "tinjau dulu", dan akan ikut memblokir halaman lain.

## Aturan

- Daftar IP/CIDR bisa diisi untuk **seluruh perusahaan** dan untuk **tiap lokasi**; keduanya digabung.
- Daftar Wi-Fi diisi per lokasi: BSSID (alamat pemancar) dan/atau nama (SSID). Bila BSSID diisi, nama
  tidak dipakai mencocokkan. Entri yang hanya bernama mudah ditiru dan diberi peringatan.
- Setiap jenis yang diisi harus terpenuhi: bila ada daftar IP, IP harus cocok; bila ada daftar Wi-Fi,
  Wi-Fi harus cocok. Browser tidak bisa membaca Wi-Fi, jadi di lokasi berdaftar Wi-Fi absen dari
  browser dianggap di luar jaringan.
- Tiap lokasi memilih akibatnya: **tinjau** (bawaan: minta alasan, absen menunggu tinjauan, sama
  seperti di luar radius) atau **tolak**. Bawaannya tinjau agar salah ketik tidak mengunci satu kantor.
- Penugasan **fleksibel** (pekerja lapangan) tidak diperiksa, sama seperti radius.
- Absen **offline** tidak dinilai: jaringan saat mengirim bukan jaringan saat absen. Ia memang selalu
  menunggu tinjauan.
- Tiap absen menyimpan IP, SSID, BSSID, dan hasilnya (cocok, tidak, atau tidak diperiksa). Umurnya
  mengikuti retensi absen.

## Alamat IP yang dipercaya

`X-Forwarded-For` hanya dipercaya dari proksi di `TRUSTED_PROXIES` (bawaan framework). Untuk susunan
di belakang CDN yang mengirim alamat klien di header sendiri, `CLIENT_IP_HEADER` (mis.
`CF-Connecting-IP`) dibaca **hanya** bila yang menyambung adalah proksi tepercaya.

## Yang dipercaya dari klien

Wi-Fi hanya diterima dari API aplikasi (token). Formulir web mengabaikan `wifi_ssid` dan `wifi_bssid`:
browser tidak bisa membacanya, dan kolom yang bisa diisi sendiri lewat alat pengembang tidak boleh
dianggap bukti. Karena itu dari browser, lokasi yang mendaftar Wi-Fi selalu "di luar jaringan".
Nama dan BSSID bukan bagian dari sidik idempotensi: itu keadaan sekitar, bukan maksud permintaan, dan
pengiriman ulang dari Wi-Fi lain tidak boleh ditolak sebagai kunci yang dipakai ulang.

## Kontrak API

`POST /attendance/clock-in` dan `clock-out` menerima `wifi_ssid` dan `wifi_bssid` (opsional). Aplikasi
ESS mengirimnya bila sistem operasi mengizinkan. iOS memerlukan entitlement "Access WiFi Information"
(akun Apple Developer berbayar) yang tidak dipasang otomatis.

## Batas yang diketahui

SSID dan BSSID dilaporkan ponsel dan bisa dipalsukan pada perangkat yang dimodifikasi; IP dilihat
server dan jauh lebih sulit dipalsukan. Untuk penegakan yang kuat, isi daftar IP.
