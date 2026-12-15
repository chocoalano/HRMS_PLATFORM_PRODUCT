<script setup lang="ts">
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import type { Choice } from '@/shared/types';
import { employeeRoutes } from '../../api/routes';
import EmployeeForm from '../../components/EmployeeForm.vue';
import type { Employee, EmployeeStatus, Gender, StructureNames } from '../../types';

defineProps<{
    tenant: string;
    /** `null` on the page that adds an employee. */
    employee: Employee | null;
    statuses: Choice<EmployeeStatus>[];
    genders: Choice<Gender>[];
    structure: StructureNames;
}>();

const guide = {
    id: 'formulir-karyawan',
    tour: [
        {
            target: 'identitas',
            title: 'Identitas',
            text: 'Nomor karyawan harus unik. Email dipakai untuk menautkan akun orang ini.',
        },
        {
            target: 'pekerjaan',
            title: 'Pekerjaan',
            text: 'Status, departemen, jabatan, dan tanggal masuk. Boleh dilengkapi kemudian.',
        },
        {
            target: 'simpan',
            title: 'Simpan',
            text: 'Bila ada yang salah, kursor pindah ke isian yang perlu diperbaiki.',
        },
    ],
    steps: [
        'Isi nomor karyawan, nama lengkap, email, dan status. Kolom lain boleh dilengkapi kemudian.',
        'Untuk tanggal, tekan kotaknya, pilih bulan dan tahun, lalu tekan harinya.',
        'Tekan tombol simpan di bawah. Bila ada yang salah, kursor pindah ke isian yang perlu diperbaiki.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="employee ? `Ubah ${employee.full_name}` : 'Tambah karyawan'"
        description="Nomor karyawan, nama lengkap, email, dan status wajib diisi. Kolom lain boleh kosong."
        :back="
            employee
                ? { href: employeeRoutes.show(employee.id), label: employee.full_name }
                : { href: employeeRoutes.list, label: 'Karyawan' }
        "
    />

    <EmployeeForm
        :tenant="tenant"
        :employee="employee"
        :statuses="statuses"
        :genders="genders"
        :structure="structure"
    />
</template>
