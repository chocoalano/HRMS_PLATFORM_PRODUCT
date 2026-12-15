<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import {
    CalendarPlusIcon,
    ClockPlusIcon,
    PencilIcon,
    ShieldCheckIcon,
    TimerIcon,
    UploadIcon,
    UserRoundIcon,
    UsersIcon,
} from '@lucide/vue';
import { computed, type Component } from 'vue';

import { attendanceRoutes } from '@/domains/attendance';
import { EmployeeStats, employeeRoutes } from '@/domains/employees';
import { leaveRoutes } from '@/domains/leave';
import { overtimeRoutes } from '@/domains/overtime';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card } from '@/shared/components/ui/card';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import type { Permission } from '@/shared/types';
import type { StatusCounts } from '@/domains/employees';
import GetStarted from '../components/GetStarted.vue';
import type { Step } from '../types';

const props = defineProps<{
    tenant: { name: string; slug: string | null };
    /** `null` for someone who may not see employees. */
    counts: StatusCounts | null;
    /** Where the person stands in getting started. */
    start: Step[];
}>();

type Shortcut = {
    href: string;
    title: string;
    description: string;
    icon: Component;
    permission: Permission;
};

const shortcuts: Shortcut[] = [
    {
        href: employeeRoutes.list,
        title: 'Karyawan',
        description: 'Cari, tambah, dan perbarui data karyawan.',
        icon: UsersIcon,
        permission: 'employees.view',
    },
    {
        href: employeeRoutes.newImport,
        title: 'Impor',
        description: 'Masukkan banyak karyawan sekaligus dari file Excel atau CSV.',
        icon: UploadIcon,
        permission: 'employees.import',
    },
    {
        href: employeeRoutes.people,
        title: 'Izin',
        description: 'Atur peran dan izin setiap orang di organisasi ini.',
        icon: ShieldCheckIcon,
        permission: 'permissions.manage',
    },
    {
        href: employeeRoutes.profile,
        title: 'Profil saya',
        description: 'Lihat data karyawan Anda dan perbarui kontak Anda.',
        icon: UserRoundIcon,
        permission: 'self.view',
    },
];

const requests = [
    { href: leaveRoutes.mine, label: 'Ajukan cuti', icon: CalendarPlusIcon },
    { href: overtimeRoutes.mine, label: 'Ajukan lembur', icon: ClockPlusIcon },
    { href: attendanceRoutes.mine, label: 'Koreksi absen', icon: TimerIcon },
    { href: employeeRoutes.profile, label: 'Ubah data pribadi', icon: PencilIcon },
];

const page = usePage();
const { can } = useWorkspace();
const available = computed(() => shortcuts.filter((shortcut) => can(shortcut.permission)));

const greeting = computed(() => {
    const hour = new Date().getHours();
    const time = hour < 11 ? 'pagi' : hour < 15 ? 'siang' : hour < 18 ? 'sore' : 'malam';
    const name = page.props.auth.user?.name;

    return name ? `Selamat ${time}, ${name}` : `Selamat ${time}`;
});

const starting = computed(() => props.start.some((step) => !step.optional && !step.done));

const guide = computed(() => ({
    id: 'ringkasan',
    tour: [
        {
            target: 'mulai',
            title: 'Mulai di sini',
            text: 'Kerjakan dari atas ke bawah. Tombol di tiap baris membawa Anda ke tempat mengerjakannya.',
        },
        { target: 'aksi', title: 'Ajukan', text: 'Jalan pintas untuk pengajuan Anda sendiri.' },
        { target: 'angka', title: 'Jumlah karyawan', text: 'Dihitung dari data karyawan saat ini, menurut status.' },
        { target: 'pintasan', title: 'Pintasan', text: 'Langsung ke pekerjaan yang boleh Anda lakukan.' },
        {
            target: 'menu',
            title: 'Menu',
            text: 'Semua modul ada di sini. Nama organisasi di atasnya dipakai untuk berganti organisasi.',
        },
    ],
    steps: [
        ...(starting.value
            ? ['Selesaikan daftar Mulai di sini lebih dulu; daftarnya hilang bila yang wajib sudah beres.']
            : []),
        'Lihat jumlah karyawan menurut status, bila Anda boleh melihat data karyawan.',
        'Pilih salah satu kotak Pintasan untuk langsung ke pekerjaan yang Anda perlukan.',
        'Semua modul juga ada di menu samping; ganti organisasi dari nama organisasi di atas menu.',
    ],
}));
</script>

<template>
    <PageHeader
        :title="greeting"
        head-title="Ringkasan"
        :description="`Anda sedang bekerja di ${tenant.name}.`"
        :guide="guide"
    />

    <GetStarted :steps="start" />

    <section v-if="can('self.view')" data-tour="aksi" aria-labelledby="aksi" class="mb-6">
        <h2 id="aksi" class="mb-3 text-base font-medium">Ajukan</h2>
        <ul class="flex flex-wrap gap-2">
            <li v-for="request in requests" :key="request.href">
                <Button as-child variant="outline">
                    <Link :href="request.href">
                        <component :is="request.icon" aria-hidden="true" />
                        {{ request.label }}
                    </Link>
                </Button>
            </li>
        </ul>
    </section>

    <EmployeeStats data-tour="angka" v-if="counts" :counts="counts" class="mb-6" />

    <section data-tour="pintasan" aria-labelledby="pintasan">
        <h2 id="pintasan" class="mb-3 text-base font-medium">Pintasan</h2>
        <ul v-if="available.length > 0" class="grid gap-3 sm:grid-cols-2 sm:gap-4">
            <li v-for="shortcut in available" :key="shortcut.href">
                <Link
                    :href="shortcut.href"
                    class="block h-full rounded-xl outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                >
                    <Card class="h-full flex-row items-start gap-4 p-4 transition hover:shadow-md hover:ring-ring">
                        <span class="flex size-10 shrink-0 items-center justify-center rounded-lg border bg-muted">
                            <component :is="shortcut.icon" aria-hidden="true" class="size-5" />
                        </span>
                        <span class="flex flex-col gap-1">
                            <span class="font-medium">{{ shortcut.title }}</span>
                            <span class="text-muted-foreground">{{ shortcut.description }}</span>
                        </span>
                    </Card>
                </Link>
            </li>
        </ul>
        <Card v-else class="items-center px-6 py-10 text-center">
            <p class="font-medium">Belum ada menu yang bisa Anda buka di {{ tenant.name }}</p>
            <p class="text-muted-foreground">
                Minta orang yang mengatur izin di organisasi ini memberi Anda peran yang sesuai.
            </p>
        </Card>
    </section>
</template>
