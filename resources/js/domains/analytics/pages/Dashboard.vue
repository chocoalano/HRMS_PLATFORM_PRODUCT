<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import {
    CalendarPlusIcon,
    ChartNoAxesColumnIcon,
    ClockPlusIcon,
    ListChecksIcon,
    PencilIcon,
    ShieldCheckIcon,
    TimerIcon,
    UploadIcon,
    UserRoundIcon,
    UsersIcon,
} from '@lucide/vue';
import { computed, ref, watch, type Component } from 'vue';

import { attendanceRoutes } from '@/domains/attendance';
import { EmployeeStats, employeeRoutes } from '@/domains/employees';
import { leaveRoutes } from '@/domains/leave';
import { overtimeRoutes } from '@/domains/overtime';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Tabs, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import type { Permission } from '@/shared/types';
import type { StatusCounts } from '@/domains/employees';
import { analyticsRoutes } from '../api/routes';
import GetStarted from '../components/GetStarted.vue';
import LoadingRows from '../components/LoadingRows.vue';
import MetricCard from '../components/MetricCard.vue';
import { audienceLabels, personaHints, personaLabels } from '../schemas/labels';
import type { Board, Card as MetricCardData, Persona, Step } from '../types';

const props = defineProps<{
    tenant: { name: string; slug: string | null };
    /** `null` for someone who may not see employees. */
    counts: StatusCounts | null;
    /** Where the person stands in getting started. */
    start: Step[];
    /** Who the figures are for; `null` for someone who may not look at analytics, and not sent at all by an older server. */
    board?: Board | null;
    /** Not there until the server has read them. */
    cards?: MetricCardData[];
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

const persona = ref<Persona>(props.board?.persona ?? 'hr');

watch(persona, (value) => {
    if (value !== props.board?.persona) {
        router.get(analyticsRoutes.dashboard, { persona: value }, { preserveScroll: true, preserveState: true });
    }
});

const failed = computed(() => (props.cards ?? []).filter((card) => card.state === 'failed').length);
const everyOneFailed = computed(
    () => props.cards !== undefined && props.cards.length > 0 && failed.value === props.cards.length,
);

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
        ...(props.board
            ? [
                  {
                      target: 'metrik',
                      title: 'Angka organisasi',
                      text: 'Kartu metrik: angka bulan ini, perbandingan dengan bulan lalu, tren dua belas bulan, dan status sertifikasinya.',
                  },
              ]
            : []),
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
        ...(props.board
            ? [
                  'Baca kartu Angka organisasi. Label "Belum tersertifikasi" berarti klien belum menyetujui rumusnya; pilih Lihat perincian untuk melihat dari mana angkanya.',
              ]
            : []),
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

    <section
        v-if="board !== undefined"
        data-tour="metrik"
        aria-labelledby="angka-organisasi"
        class="mb-6 flex flex-col gap-4"
    >
        <div class="flex flex-wrap items-center justify-between gap-2">
            <h2 id="angka-organisasi" class="text-base font-medium">Angka organisasi</h2>
            <div class="flex flex-wrap items-center gap-2">
                <div v-if="board && board.offered.length > 1" data-tour="persona">
                    <Tabs v-model="persona">
                        <TabsList aria-label="Tampilan angka">
                            <TabsTrigger v-for="one in board.offered" :key="one" :value="one">
                                {{ personaLabels[one] }}
                            </TabsTrigger>
                        </TabsList>
                    </Tabs>
                </div>
                <Button v-if="board" as-child variant="outline" size="sm">
                    <Link :href="analyticsRoutes.catalog">
                        <ListChecksIcon aria-hidden="true" />
                        Katalog metrik
                    </Link>
                </Button>
            </div>
        </div>

        <Notice v-if="board === null" tone="info">
            Anda belum punya izin melihat angka analitik. Minta pengelola akses memberi izin melihat analitik.
        </Notice>
        <template v-else-if="board">
            <p v-if="board.persona" class="text-sm text-muted-foreground">
                {{ personaHints[board.persona] }} Dihitung dari {{ audienceLabels[board.audience] ?? board.audience }}.
                Tiap kartu menyebut periodenya sendiri: bulan ini sampai hari ini, kecuali kartu keterlambatan dan
                ketidakhadiran dihitung sampai kemarin (pada tanggal 1, seluruh bulan lalu).
            </p>
            <LoadingRows v-if="cards === undefined" label="Memuat angka organisasi" :rows="3" />
            <Empty v-else-if="cards.length === 0">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ChartNoAxesColumnIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada angka untuk tampilan Anda</EmptyTitle>
                    <EmptyDescription>
                        Tampilan Anda hanya mencakup data Anda sendiri, atau angkanya belum bisa dibuka: metrik payroll
                        dan legal baru tampil setelah disertifikasi.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <template v-else>
                <Notice v-if="everyOneFailed" tone="danger" title="Angka gagal dimuat">
                    Semua metrik gagal dibaca. Muat ulang halaman; bila tetap gagal, hubungi admin.
                </Notice>
                <ul class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
                    <li v-for="card in cards" :key="card.metric">
                        <MetricCard :card="card" />
                    </li>
                </ul>
            </template>
        </template>
    </section>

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
