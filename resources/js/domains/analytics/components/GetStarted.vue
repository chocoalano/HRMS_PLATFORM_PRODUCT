<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { CircleCheckIcon, CircleIcon, LockIcon } from '@lucide/vue';
import { computed } from 'vue';

import { attendanceRoutes } from '@/domains/attendance';
import { employeeRoutes } from '@/domains/employees';
import { organizationRoutes } from '@/domains/organization';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Progress } from '@/shared/components/ui/progress';
import type { Step } from '../types';

const props = defineProps<{ steps: Step[] }>();

const page = usePage();
const email = computed(() => page.props.auth.user?.email ?? 'akun Anda');

const required = computed(() => props.steps.filter((step) => !step.optional));
const finished = computed(() => required.value.filter((step) => step.done).length);
const percent = computed(() => (required.value.length ? (finished.value / required.value.length) * 100 : 100));
/** The card is for getting there: once everything needed is done it goes away. */
const open = computed(() => finished.value < required.value.length);
const needsRole = computed(() => props.steps.some((step) => step.key === 'roles' && !step.done));

type Copy = {
    title: string;
    /** What the person does, or who does it for them. */
    how: string;
    waiting?: string;
    action?: { label: string; href: string };
};

const setUp = { label: 'Pengaturan absensi', href: attendanceRoutes.setup };

const copy = computed<Record<Step['key'], Copy>>(() => ({
    roles: {
        title: 'Beri diri Anda peran HR',
        how: 'Di halaman Izin, pilih nama Anda lalu beri peran HR Manager.',
        action: { label: 'Buka Izin', href: employeeRoutes.people },
    },
    structure: {
        title: 'Susun departemen dan jabatan',
        how: 'Dipakai saat mengisi data karyawan dan perubahan kerja.',
        action: { label: 'Buka Struktur', href: organizationRoutes.structure },
    },
    employees: {
        title: 'Tambah data karyawan',
        how: 'Satu per satu, atau sekaligus lewat Impor. Isi email mereka agar akunnya tertaut sendiri.',
        action: { label: 'Tambah karyawan', href: employeeRoutes.create },
    },
    sites: {
        title: 'Buat lokasi absensi',
        how: 'Titik dan radius tempat karyawan boleh absen.',
        action: setUp,
    },
    shifts: {
        title: 'Buat pola shift',
        how: 'Jam masuk dan pulang, untuk menghitung terlambat dan lembur.',
        action: setUp,
    },
    assignments: {
        title: 'Tugaskan karyawan ke lokasi',
        how: 'Tanpa penugasan, mereka belum bisa absen.',
        action: setUp,
    },
    linked: {
        title: 'Akun Anda tertaut ke data karyawan',
        how: `Tambahkan data Anda dengan email ${email.value}; akun tertaut sendiri. Bila datanya sudah ada, buka datanya lalu tautkan akun.`,
        waiting: `Minta HR menambahkan data karyawan Anda dengan email ${email.value}.`,
        action: { label: 'Tambah data saya', href: employeeRoutes.create },
    },
    my_site: {
        title: 'Anda punya lokasi absensi',
        how: 'Tugaskan diri Anda ke sebuah lokasi.',
        waiting: 'Minta HR menugaskan Anda ke lokasi absensi.',
        action: setUp,
    },
    first_punch: {
        title: 'Absen pertama Anda',
        how: 'Di halaman Absensi saya, tekan tombol absen dan izinkan akses lokasi.',
        waiting: 'Terbuka setelah akun tertaut dan lokasi ditugaskan.',
        action: { label: 'Buka Absensi saya', href: attendanceRoutes.mine },
    },
}));

/** What a step the person may not do yet says instead of how. */
function waiting(step: Step) {
    return (
        copy.value[step.key].waiting ??
        (needsRole.value ? 'Terbuka setelah Anda punya peran HR.' : 'Dikerjakan oleh HR yang berhak.')
    );
}
</script>

<template>
    <Card v-if="open" class="mb-6" data-tour="mulai">
        <CardHeader class="flex flex-col gap-2">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
                <h2 class="text-base font-medium">Mulai di sini</h2>
                <p class="text-sm text-muted-foreground">{{ finished }} dari {{ required.length }} selesai</p>
            </div>
            <Progress :model-value="percent" aria-label="Kemajuan persiapan" />
        </CardHeader>
        <CardContent>
            <ol class="divide-y">
                <li v-for="step in steps" :key="step.key" class="flex flex-wrap items-start gap-3 py-3 first:pt-0">
                    <CircleCheckIcon v-if="step.done" aria-hidden="true" class="mt-0.5 size-5 text-primary" />
                    <LockIcon
                        v-else-if="!step.allowed"
                        aria-hidden="true"
                        class="mt-0.5 size-5 text-muted-foreground"
                    />
                    <CircleIcon v-else aria-hidden="true" class="mt-0.5 size-5 text-muted-foreground" />
                    <div class="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
                        <p class="flex flex-wrap items-center gap-2 font-medium">
                            <span :class="{ 'text-muted-foreground line-through': step.done }">
                                {{ copy[step.key].title }}
                            </span>
                            <Badge v-if="step.optional && !step.done" variant="outline">Pilihan</Badge>
                            <span v-if="step.done" class="sr-only">(selesai)</span>
                        </p>
                        <p v-if="!step.done" class="max-w-prose text-sm break-words text-muted-foreground">
                            {{ step.allowed ? copy[step.key].how : waiting(step) }}
                        </p>
                    </div>
                    <Button
                        v-if="!step.done && step.allowed && copy[step.key].action"
                        as-child
                        size="sm"
                        variant="outline"
                    >
                        <Link :href="copy[step.key].action!.href">{{ copy[step.key].action!.label }}</Link>
                    </Button>
                </li>
            </ol>
        </CardContent>
    </Card>
</template>
