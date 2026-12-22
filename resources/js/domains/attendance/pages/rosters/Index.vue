<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { CalendarDaysIcon, ChevronLeftIcon, ChevronRightIcon } from '@lucide/vue';
import { computed } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { addDays, formatDate } from '@/shared/lib/format';
import { attendanceRoutes } from '../../api/routes';
import RosterFill from '../../components/RosterFill.vue';
import RosterTable from '../../components/RosterTable.vue';
import type { PersonChoice, RosterEntry, Shift } from '../../types';

const props = defineProps<{
    tenant: string;
    week: string;
    days: string[];
    people: PersonChoice[];
    entries: RosterEntry[];
    shifts: Shift[];
    can: { all: boolean };
}>();

const guide = computed(() => ({
    id: 'roster',
    tour: [
        { target: 'minggu', title: 'Pindah minggu', text: 'Lihat atau susun minggu sebelumnya dan berikutnya.' },
        { target: 'isi', title: 'Isi jadwal', text: 'Pilih orang, rentang tanggal, hari, lalu shift atau libur.' },
        { target: 'tabel', title: 'Jadwal minggu ini', text: 'Tombol silang menghapus satu jadwal.' },
    ],
    steps: [
        props.can.all
            ? 'Anda bisa menjadwalkan semua karyawan.'
            : 'Anda bisa menjadwalkan karyawan yang langsung melapor kepada Anda.',
        'Isi jadwal: pilih orang, rentang tanggal, hari, lalu shift atau libur. Untuk split shift, centang shift kedua.',
        'Salin minggu sebelumnya menyalin susunan shiftnya ke hari yang masih kosong, dengan jam shift yang berlaku sekarang. Shift yang diarsipkan dilewati.',
        'Shift malam dicatat pada tanggal mulainya.',
        'Hapus satu jadwal dengan tombol silang di tabel.',
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Roster"
        :description="`Jadwal kerja ${formatDate(week)} sampai ${formatDate(addDays(week, 6))}.`"
    >
        <template #actions>
            <div class="flex flex-wrap gap-2" data-tour="minggu">
                <Button as-child variant="outline" size="sm">
                    <Link :href="attendanceRoutes.rosterWeek(addDays(week, -7))">
                        <ChevronLeftIcon aria-hidden="true" />
                        Minggu sebelumnya
                    </Link>
                </Button>
                <Button as-child variant="outline" size="sm">
                    <Link :href="attendanceRoutes.rosterWeek(addDays(week, 7))">
                        Minggu berikutnya
                        <ChevronRightIcon aria-hidden="true" />
                    </Link>
                </Button>
            </div>
        </template>
    </PageHeader>

    <Empty v-if="!people.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><CalendarDaysIcon /></EmptyMedia>
            <EmptyTitle>Belum ada yang bisa dijadwalkan</EmptyTitle>
            <EmptyDescription> Jadwal dapat disusun untuk karyawan aktif yang melapor kepada Anda. </EmptyDescription>
        </EmptyHeader>
    </Empty>
    <div v-else :key="week" class="flex flex-col gap-6">
        <RosterFill data-tour="isi" :tenant="tenant" :week="week" :people="people" :shifts="shifts" />
        <div data-tour="tabel">
            <RosterTable :tenant="tenant" :week="week" :days="days" :people="people" :entries="entries" />
        </div>
    </div>
</template>
