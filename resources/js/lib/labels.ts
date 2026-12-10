import type { EmployeeStatus, Gender, Permission, Role } from '@/types';

/** What each permission lets a person do, as the people pages name it. */
export const permissionLabels: Record<Permission, string> = {
    'employees.view': 'Melihat data karyawan',
    'employees.create': 'Menambah karyawan',
    'employees.update': 'Mengubah data karyawan dan menautkan akun',
    'employees.delete': 'Menghapus karyawan',
    'employees.import': 'Mengimpor karyawan dari file',
    'employees.export': 'Mengekspor data karyawan',
    'permissions.manage': 'Mengatur peran dan izin orang lain',
    'self.view': 'Melihat profil sendiri',
    'self.update': 'Mengubah telepon dan alamat sendiri',
};

export const roleLabels: Record<Role, string> = {
    employee: 'Karyawan',
    hr_officer: 'Staf HR',
    hr_manager: 'Manajer HR',
};

/** What each role holds. Keep in step with `DEFAULT_ROLES` in `src/actions/access.rs`. */
export const roleDescriptions: Record<Role, string> = {
    employee: 'Melihat profil sendiri serta mengubah telepon dan alamatnya.',
    hr_officer: 'Melihat, menambah, mengubah, mengimpor, dan mengekspor data karyawan.',
    hr_manager: 'Semua izin Staf HR, ditambah menghapus karyawan.',
};

/** For pages the server sends no `statuses` to; where it does, its labels are shown. */
export const statusLabels: Record<EmployeeStatus, string> = {
    active: 'Aktif',
    inactive: 'Tidak aktif',
    terminated: 'Berhenti',
};

/** For pages the server sends no `genders` to. */
export const genderLabels: Record<Gender, string> = {
    male: 'Laki-laki',
    female: 'Perempuan',
};
