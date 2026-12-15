# Rencana: Kelengkapan Task 01–05

Spec: `docs/superpowers/specs/2026-12-14-kelengkapan-task-01-05-design.md`.

Aturan: tes gagal dulu; kontrol hanya shadcn-vue; setiap halaman punya `guide` dan `tour`; UI Indonesia; migrasi tenant baru (jangan ubah yang sudah diterapkan); hapus database tes dan buktikan bersih; jangan commit; migrasi dev hanya dengan izin pengguna (290000 dan 300000 pun belum).

- [x] 1. Backup berkas: `files:backup`, `files:restore`, jadwal, tes (O1)
- [x] 2. Cuti setengah hari (C1): migrasi satuan, domain, payroll, UI
- [x] 3. Jatah otomatis, carry-over, hangus (C2–C4): migrasi, `leave:accrue`, UI jenis cuti dan saldo
- [x] 4. Cuti bersama (C5)
- [x] 5. Kalender tim (C6)
- [x] 6. Tukar shift (A2)
- [x] 7. Absen offline (A1): server, antrean browser, service worker
- [x] 8. Mesin absensi: PIN, impor log, API (A3)
- [x] 9. Pembatasan cabang (S1), dengan tes kebocoran atas semua route GET
- [x] 10. Laporan (R1)
- [x] 11. Retensi (T1)
- [x] 12. Runbook staging/produksi (O2)
- [x] 13. Verifikasi penuh (HRMS, SSO-AUTH, frontend), dokumen, laporan
  - SSO-AUTH: 2 tes password di `tenant_isolation` gagal di mesin ini karena PostgreSQL lokal memakai `trust`.
