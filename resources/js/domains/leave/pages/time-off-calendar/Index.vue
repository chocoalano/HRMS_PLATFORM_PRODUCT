<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { UsersRoundIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDate } from '@/shared/lib/format';
import { leaveRoutes } from '../../api/routes';
import { monthOptions, relationLabels, stretches } from '../../schemas/calendar';
import type { CalendarAway, CalendarDay, CalendarMember } from '../../types';

const props = defineProps<{
    tenant: string;
    month: string;
    sees_all: boolean;
    days: CalendarDay[];
    members: CalendarMember[];
}>();

const department = ref('');
const departments = computed(() => [
    { value: '', label: 'Semua departemen' },
    ...[...new Set(props.members.flatMap((one) => (one.department ? [one.department] : [])))]
        .sort()
        .map((name) => ({ value: name, label: name })),
]);
const shown = computed(() => props.members.filter((one) => !department.value || one.department === department.value));
const away = computed(() => shown.value.filter((one) => one.away.length));
const months = computed(() => monthOptions(props.month));

function open(month: string) {
    router.get(leaveRoutes.calendar, { tenant: props.tenant, month }, { preserveScroll: true, replace: true });
}

const on = (member: CalendarMember, date: string): CalendarAway | undefined =>
    member.away.find((one) => one.date === date);

function mark(entry: CalendarAway): string {
    if (entry.pending) return 'border-2 border-dashed border-primary';

    return entry.portion
        ? 'border-2 border-primary bg-linear-to-r from-primary from-50% to-transparent to-50%'
        : 'bg-primary';
}

function spoken(entry: CalendarAway): string {
    const half = entry.portion ? `, paruh ${entry.portion === 'first_half' ? 'pertama' : 'kedua'}` : '';

    return `${entry.label}${half}${entry.pending ? ', menunggu persetujuan' : ''}`;
}

const guide = computed(() => ({
    id: 'kalender-cuti',
    tour: [
        { target: 'bulan', title: 'Pilih bulan', text: 'Lihat siapa yang tidak masuk di bulan lalu atau mendatang.' },
        {
            target: 'kalender',
            title: 'Kalender tim',
            text: 'Kotak penuh berarti cuti sehari, setengah penuh berarti setengah hari, garis putus-putus belum disetujui.',
        },
        { target: 'daftar', title: 'Daftar', text: 'Tanggal yang sama ditulis lengkap, enak dibaca di ponsel.' },
    ],
    steps: [
        props.sees_all
            ? 'Anda melihat semua karyawan. Persempit dengan memilih departemen.'
            : 'Anda melihat atasan, rekan satu atasan, dan bawahan Anda.',
        'Jenis cuti hanya terlihat oleh yang bersangkutan, atasannya, dan HR. Rekan hanya melihat tanda cuti.',
        'Kolom berwarna abu-abu adalah akhir pekan atau hari libur.',
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :back="{ href: leaveRoutes.mine, label: 'Cuti saya' }"
        title="Kalender tim"
        description="Siapa yang cuti, dan kapan."
    />

    <div class="mb-6 flex flex-wrap gap-3">
        <div data-tour="bulan" class="w-full sm:w-56">
            <OptionSelect
                id="calendar-month"
                class="w-full"
                aria-label="Bulan"
                :model-value="month"
                :options="months"
                @update:model-value="open"
            />
        </div>
        <div v-if="sees_all && departments.length > 2" class="w-full sm:w-56">
            <OptionSelect
                id="calendar-department"
                v-model="department"
                class="w-full"
                aria-label="Departemen"
                :options="departments"
            />
        </div>
    </div>

    <Empty v-if="!members.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><UsersRoundIcon /></EmptyMedia>
            <EmptyTitle>Belum ada tim untuk ditampilkan</EmptyTitle>
            <EmptyDescription>
                Tim dibaca dari garis atasan. Minta HR menghubungkan akun Anda dan mengisi atasan Anda.
            </EmptyDescription>
        </EmptyHeader>
    </Empty>
    <div v-else class="flex flex-col gap-6">
        <Card data-tour="kalender">
            <CardContent>
                <Table class="text-xs">
                    <TableHeader>
                        <TableRow>
                            <TableHead class="sticky left-0 z-10 min-w-40 bg-card">Nama</TableHead>
                            <TableHead
                                v-for="day in days"
                                :key="day.date"
                                class="w-8 px-1 text-center tabular-nums"
                                :class="{ 'bg-muted': day.off }"
                                :title="day.holiday ?? day.collective ?? formatDate(day.date)"
                            >
                                {{ Number(day.date.slice(8)) }}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="member in shown" :key="member.id">
                            <TableCell class="sticky left-0 z-10 bg-card">
                                <span class="block font-medium">{{ member.name }}</span>
                                <span class="text-muted-foreground">
                                    {{
                                        member.relation === 'other'
                                            ? member.department
                                            : relationLabels[member.relation]
                                    }}
                                </span>
                            </TableCell>
                            <TableCell
                                v-for="day in days"
                                :key="day.date"
                                class="px-1 text-center"
                                :class="{ 'bg-muted': day.off }"
                            >
                                <span
                                    v-if="on(member, day.date)"
                                    role="img"
                                    class="inline-block size-4 rounded-sm align-middle"
                                    :class="mark(on(member, day.date)!)"
                                    :aria-label="`${member.name}, ${formatDate(day.date)}: ${spoken(on(member, day.date)!)}`"
                                    :title="spoken(on(member, day.date)!)"
                                />
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card data-tour="daftar">
            <CardHeader>
                <h2 class="text-base font-medium">Yang tidak masuk bulan ini</h2>
            </CardHeader>
            <CardContent>
                <p v-if="!away.length" class="text-sm text-muted-foreground">Tidak ada yang cuti bulan ini.</p>
                <ul v-else class="divide-y">
                    <li v-for="member in away" :key="member.id" class="py-3 first:pt-0">
                        <p class="font-medium">{{ member.name }}</p>
                        <ul class="text-sm text-muted-foreground">
                            <li v-for="one in stretches(member.away)" :key="one.from">
                                {{ formatDate(one.from) }}{{ one.to === one.from ? '' : ` – ${formatDate(one.to)}` }}:
                                {{ spoken(one.entry) }}
                            </li>
                        </ul>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
