<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { ShieldCheckIcon, UploadIcon, UserRoundIcon, UsersIcon } from '@lucide/vue';
import { computed, type Component } from 'vue';

import PageHeader from '@/components/PageHeader.vue';
import type { Permission } from '@/types';

defineProps<{
    tenant: { name: string; slug: string | null };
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
        href: '/employees',
        title: 'Karyawan',
        description: 'Cari, tambah, dan perbarui data karyawan.',
        icon: UsersIcon,
        permission: 'employees.view',
    },
    {
        href: '/employee-imports/create',
        title: 'Impor',
        description: 'Masukkan banyak karyawan sekaligus dari file Excel atau CSV.',
        icon: UploadIcon,
        permission: 'employees.import',
    },
    {
        href: '/people',
        title: 'Izin',
        description: 'Atur peran dan izin setiap orang di organisasi ini.',
        icon: ShieldCheckIcon,
        permission: 'permissions.manage',
    },
    {
        href: '/profile',
        title: 'Profil saya',
        description: 'Lihat data karyawan Anda dan perbarui kontak Anda.',
        icon: UserRoundIcon,
        permission: 'self.view',
    },
];

const page = usePage();
const available = computed(() => shortcuts.filter((shortcut) => page.props.auth.can[shortcut.permission]));

const greeting = computed(() => {
    const hour = new Date().getHours();
    const time = hour < 11 ? 'pagi' : hour < 15 ? 'siang' : hour < 18 ? 'sore' : 'malam';
    const name = page.props.auth.user?.name;

    return name ? `Selamat ${time}, ${name}` : `Selamat ${time}`;
});
</script>

<template>
    <PageHeader :title="greeting" head-title="Dasbor" :description="`Anda sedang bekerja di ${tenant.name}.`" />

    <section aria-labelledby="pintasan">
        <h2 id="pintasan" class="mb-3 text-base font-medium">Pintasan</h2>
        <ul v-if="available.length > 0" class="grid gap-3 sm:grid-cols-2">
            <li v-for="shortcut in available" :key="shortcut.href">
                <Link
                    :href="shortcut.href"
                    class="flex h-full items-start gap-4 rounded-xl border bg-background p-4 transition-colors outline-none hover:bg-muted/60 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"
                >
                    <span class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted">
                        <component :is="shortcut.icon" aria-hidden="true" class="size-4" />
                    </span>
                    <span class="flex flex-col gap-1">
                        <span class="font-medium">{{ shortcut.title }}</span>
                        <span class="text-sm text-muted-foreground">{{ shortcut.description }}</span>
                    </span>
                </Link>
            </li>
        </ul>
        <div v-else class="rounded-xl border border-dashed bg-background px-6 py-10 text-center">
            <p class="font-medium">Belum ada menu yang bisa Anda buka di {{ tenant.name }}</p>
            <p class="mt-1 text-sm text-muted-foreground">
                Minta orang yang mengatur izin di organisasi ini memberi Anda peran yang sesuai.
            </p>
        </div>
    </section>
</template>
