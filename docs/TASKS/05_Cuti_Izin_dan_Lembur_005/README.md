# Task 005 — Cuti, Izin, dan Lembur

**Status:** `PARTIAL_RUNTIME`  
**Fase:** P2  
**Owner:** HR Policy + Operations  
**Dependensi:** 003, 004, 006

## Yang sudah ada di runtime (2026-12-14)

Keputusan produknya di [rancangan cuti, lembur, persetujuan, dan payroll](../../superpowers/specs/2026-12-14-cuti-lembur-persetujuan-payroll-design.md).

- Jenis cuti dengan aturan dasar menurut UU 13/2003, saldo berbentuk buku besar, pemberian jatah, pengajuan hari penuh atau setengah hari dengan lampiran, pembatalan.
- Hari kerja (5 atau 6 hari seminggu) dan hari libur per tenant.
- Lembur diajukan sebelum atau paling lambat 7 hari sesudahnya, dengan batas dan pengali PP 35/2021; yang dibayar dicocokkan dengan absensi.
- Cuti setengah hari, jatah otomatis bulanan atau tahunan, carry-over dan hangus, cuti bersama, kalender tim, dan laporan cuti serta lembur.
- Belum ada: cuti per jam, cek kekurangan staf, delegasi.

## Architecture placement

- Backend owner: `src/domains/leave` dan `src/domains/overtime`; shared approval contract dipakai melalui public service port.
- Frontend owner: `resources/js/domains/leave` dan `resources/js/domains/overtime`.
- Ledger/rule calculation tidak ditempatkan di handler atau frontend; frontend hanya menampilkan server result/policy version.

## Fondasi

- Semua policy versioned/effective-dated per tenant/company/branch/role/shift.
- Leave balance berbentuk ledger, bukan angka yang ditimpa; overtime calculation menyimpan rule version dan input/output.
- Approval, evidence, payroll mapping, dan audit adalah bagian dari satu request lifecycle.

## Masterdata

- Leave types: paid, special, sick, unpaid, half-day/hour.
- Accrual: upfront/monthly, waiting period, carry-over, expiry, collective holiday.
- Overtime rule: workday/weekend/national holiday, multiplier, eligibility, time-off-in-lieu.
- Employee balance, request, attachment/doctor note, attendance match, approval chain.

## Logika bisnis

1. Balance dihitung dari opening/accrual/used/expired/adjustment ledger.
2. Leave request memvalidasi eligibility, overlap team staffing, balance, attachment, half-day/hour duration.
3. Collective holiday memakai preview/dry-run dan compensating adjustment jika kebijakan berubah.
4. Overtime wajib pre-approval kecuali emergency policy; actual interval dicocokkan dengan attendance.
5. Rumus PP 35/2021 memakai test vectors dan rule version; custom multiplier hanya jika policy owner menyetujui.
6. Request yang sudah masuk payroll snapshot tidak dihapus; koreksi melalui reopen/compensating event.

## Integrasi & pelaporan

- API: `/time-off/*`, `/overtime/requests`, `/approvals` (lihat OpenAPI).
- Approval/delegation memakai organization graph dan SSO membership; notification memiliki retry/DLQ.
- Payroll menerima approved unpaid leave, overtime multiplier, leave deduction, dan correction events.
- Reports: leave balance/expiry, overlap, sick evidence, approval aging, overtime cost/hours, multiplier, unapproved overtime, manager/department anomaly.

## Goals penerapan

- Tidak ada saldo cuti yang berubah tanpa ledger dan audit.
- Approval leave/overtime dapat diselesaikan mobile dalam SLA.
- Overtime amount dapat direproduksi dari input, policy version, dan calculation result.
- Payroll tidak menerima request yang belum approved atau sudah berada pada cutoff lock.

## Dokumentasi penggunaan

### Employee

1. Lihat balance dan expiry.
2. Pilih leave type yang eligible, isi tanggal/durasi/reason/evidence.
3. Untuk lembur, isi waktu, alasan, budget code, dan submit sebelum bekerja bila policy meminta.

### Manager/HR

1. Buka approval inbox dan team calendar.
2. Review staffing conflict, evidence, attendance match, dan calculation preview.
3. Approve/reject dengan reason; gunakan delegation jika sedang tidak bertugas.

### Troubleshooting

- Balance salah: buka ledger/recalculation, jangan edit total langsung.
- Sick leave tanpa bukti: request masuk exception queue.
- Overtime salah tarif: cek day type, employment class, rule version, dan actual attendance.


### Perbaikan hasil audit (2026-12-14)

- Cuti hanya bisa diajukan paling lambat 30 hari sesudah diambil. Sebelum disetujui, saldo, jatah, dan status kerja diperiksa ulang; syarat bayar dan saldo disimpan bersama pengajuan.
- Pembatalan mengembalikan tepat hari yang dipotong, walau jenis cutinya sudah diubah.
- Jenis cuti yang tidak berlaku bagi status kerja seseorang tidak ditawarkan.
- Lembur hanya dibayar bila ada di absensi (yang tanpa jam pulang dibayar penuh dengan penanda), tidak boleh bertumpuk dengan shift kerja, dan tidak disetujui atau dibayar untuk hari sesudah orangnya keluar.
- Keputusan yang dibuat untuk lapis yang sudah lewat ditolak; `approvals:remind` mengingatkan yang menunggu setiap hari.
- Bawaan tenant baru: cuti melahirkan paling banyak 78 hari kerja dengan lampiran, dan "menantu" masuk cuti duka. Jenis cuti tenant lama tidak diubah; HR mengubahnya di halaman Kelola cuti.

Operator: jalankan `tenants:migrate` untuk `2026_12_14_290000` (syarat pada pengajuan cuti), `2026_12_14_300000` (tautan akun yang dilepas), dan `2026_12_14_310000` sampai `2026_12_14_330000` (setengah hari, jatah otomatis, cuti bersama).

## Checklist arsitektur

Dipenuhi sebelum task ini dianggap selesai (`docs/04_Architecture/Domain_Modular_Architecture.md` §7–§9):

- [ ] Kode berada di `src/domains/<domain>/` dan `resources/js/domains/<domain>/`; yang lain hanya memakai akarnya.
- [ ] Handler tanpa query atau transaksi; use case menerima `Ports`; repository menerima `TenantScope`.
- [ ] Setiap mutation punya keputusan audit, event outbox, idempotency, dan transaksi, dicatat di tabel §10.
- [ ] Job membawa `tenant_public_id`, correlation ID, actor/subject, dan idempotency key.
- [ ] Halaman punya state pending, kosong, error, dan tanpa izin, beserta tesnya.
- [ ] Tabel tenant baru di `database/tenant/`, punya `tenant_id`, tanpa mengubah berkas yang sudah dijalankan.
- [ ] `cargo test` (termasuk aturan struktur di `src/testing/architecture_tests.rs`), `npm test`, `npm run types:check`, dan `npm run build` lulus.
