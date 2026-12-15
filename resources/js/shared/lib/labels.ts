import type { Permission, Role } from '@/shared/types';

/** What each permission lets a person do, as the people pages name it. */
export const permissionLabels: Record<Permission, string> = {
    'employees.view': 'Melihat data karyawan',
    'employees.create': 'Menambah karyawan',
    'employees.update': 'Mengubah data karyawan dan menautkan akun',
    'employees.delete': 'Menghapus karyawan',
    'employees.import': 'Mengimpor karyawan dari file',
    'employees.export': 'Mengekspor data karyawan',
    'employees.invite': 'Memberi dan mencabut akses login karyawan (tidak berlaku bagi peran Karyawan di SSO)',
    'employees.sensitive': 'Melihat lengkap dan mengubah NIK, NPWP, BPJS, dan rekening',
    'permissions.manage': 'Mengatur peran dan izin orang lain',
    'self.view': 'Melihat profil sendiri',
    'self.update': 'Mengubah telepon dan alamat sendiri',
    'attendance.view': 'Melihat absensi semua karyawan',
    'attendance.manage': 'Mengatur lokasi absensi, shift, dan roster semua karyawan',
    'attendance.approve': 'Memutuskan koreksi absensi dan absen yang ditandai',
    'leave.manage': 'Mengatur jenis dan saldo cuti, serta memutuskan cuti siapa pun',
    'overtime.manage': 'Mengatur aturan lembur dan memutuskan lembur siapa pun',
    'payroll.manage': 'Mengatur gaji dan golongan, serta menjalankan simulasi payroll',
    'announcements.manage': 'Menulis, menerbitkan, dan menarik pengumuman',
    'notifications.manage': 'Mengatur email notifikasi dan mengirim ulang yang gagal',
};

export const roleLabels: Record<Role, string> = {
    employee: 'Karyawan',
    hr_officer: 'Staf HR',
    hr_manager: 'Manajer HR',
};

/** What each role holds. Keep in step with `DEFAULT_ROLES` in `src/shared/auth/access.rs`. */
export const roleDescriptions: Record<Role, string> = {
    employee: 'Melihat profil sendiri serta mengubah telepon dan alamatnya.',
    hr_officer:
        'Melihat, menambah, mengubah, mengimpor, dan mengekspor data karyawan; mengatur absensi, cuti, dan lembur; serta mengelola pengumuman.',
    hr_manager:
        'Semua izin Staf HR, ditambah menghapus karyawan, memutuskan koreksi absensi, serta mengatur gaji dan simulasi payroll.',
};
