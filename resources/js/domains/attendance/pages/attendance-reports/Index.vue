<script setup lang="ts">
import { ClockAlertIcon, DownloadIcon, LogInIcon, UsersRoundIcon } from '@lucide/vue';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { formatDate, formatDay, monthChoices } from '@/shared/lib/format';
import ReportBranches from '../../components/ReportBranches.vue';
import ReportCoverage from '../../components/ReportCoverage.vue';
import { useReportFilters } from '../../composables/useReportFilters';
import { halfLeaveLabels, sessionLabels, sessionTones } from '../../schemas/labels';
import type { BranchRecap, Coverage, FlaggedPunch, Recap, ReportRow } from '../../types';

const props = defineProps<{
    date: string;
    month: string;
    site: number | null;
    department: string | null;
    sites: { id: number; name: string }[];
    departments: string[];
    summary: { came: number; not_in: number; waiting: number };
    rows: ReportRow[];
    recap: Recap[];
    coverage: Coverage[];
    branches: BranchRecap[];
    exceptions: ReportRow[];
    anomalies: FlaggedPunch[];
    can: { see: boolean };
}>();

const { filters, apply, recapAddress } = useReportFilters(props);

const guide = {
    id: 'laporan-absensi',
    tour: [
        {
            target: 'belum-ada-tim',
            title: 'Belum ada tim',
            text: 'Laporan muncul setelah ada karyawan yang melapor kepada Anda.',
        },
        {
            target: 'saringan',
            title: 'Saringan',
            text: 'Pilih tanggal, lokasi, atau departemen untuk mempersempit laporan.',
        },
        { target: 'angka', title: 'Ringkasan hari itu', text: 'Siapa yang sudah masuk, terlambat, atau belum.' },
        {
            target: 'tab',
            title: 'Jenis laporan',
            text: 'Harian, rekap bulanan yang bisa diunduh, cakupan jadwal, perbandingan cabang, pengecualian, dan anomali lokasi.',
        },
    ],
    steps: [
        'Pilih tanggal, lokasi, atau departemen untuk mempersempit laporan.',
        'Tab Pengecualian berisi yang perlu ditindaklanjuti dalam 31 hari terakhir, beserta umurnya.',
        'Rekap bulanan bisa diunduh sebagai Excel; setiap unduhan tercatat di audit.',
        'Cakupan jadwal menunjukkan hari yang ada karyawannya belum dijadwalkan. Per cabang membandingkan kehadiran bulan yang sama.',
    ],
};

const siteOptions = computed(() => [
    { value: '', label: 'Semua lokasi' },
    ...props.sites.map((one) => ({ value: one.id.toString(), label: one.name })),
]);
const departmentOptions = computed(() => [
    { value: '', label: 'Semua departemen' },
    ...props.departments.map((name) => ({ value: name, label: name })),
]);
const monthOptions = computed(() => monthChoices(props.month));

const flags = (punch: FlaggedPunch) =>
    [
        punch.outside ? `Di luar radius (${punch.distance_m} m)` : null,
        punch.low_accuracy ? 'GPS kurang akurat' : null,
        punch.off_network ? 'Di luar jaringan kantor' : null,
        punch.mocked ? 'Lokasi palsu' : null,
        punch.face && punch.face.status !== 'matched' && punch.face.status !== 'not_checked' ? punch.face.words : null,
    ].filter((flag) => flag !== null);
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Laporan absensi"
        description="Siapa yang sudah masuk, yang terlambat, dan yang perlu ditindaklanjuti."
    />

    <Empty data-tour="belum-ada-tim" v-if="!can.see">
        <EmptyHeader>
            <EmptyMedia variant="icon"><UsersRoundIcon /></EmptyMedia>
            <EmptyTitle>Belum ada tim untuk dilaporkan</EmptyTitle>
            <EmptyDescription>
                Laporan menampilkan karyawan yang langsung melapor kepada Anda. Absensi Anda sendiri ada di halaman
                Absensi saya.
            </EmptyDescription>
        </EmptyHeader>
    </Empty>
    <div v-else class="flex flex-col gap-6">
        <div data-tour="saringan" class="grid gap-3 sm:grid-cols-3">
            <FormField id="report-date" label="Tanggal">
                <DatePicker
                    id="report-date"
                    :model-value="filters.date"
                    @update:model-value="apply({ date: $event, month: $event.slice(0, 7) })"
                />
            </FormField>
            <FormField id="report-site" label="Lokasi">
                <OptionSelect
                    id="report-site"
                    class="w-full"
                    :model-value="filters.site"
                    :options="siteOptions"
                    @update:model-value="apply({ site: $event })"
                />
            </FormField>
            <FormField id="report-department" label="Departemen">
                <OptionSelect
                    id="report-department"
                    class="w-full"
                    :model-value="filters.department"
                    :options="departmentOptions"
                    @update:model-value="apply({ department: $event })"
                />
            </FormField>
        </div>

        <div data-tour="angka">
            <Stats>
                <Stat label="Sudah masuk" :value="summary.came" :hint="`Pada ${formatDate(date)}`" :icon="LogInIcon" />
                <Stat
                    label="Belum masuk"
                    :value="summary.not_in"
                    hint="Lewat toleransi atau tanpa absen"
                    :icon="ClockAlertIcon"
                    tone="warning"
                />
                <Stat
                    label="Menunggu tinjauan"
                    :value="summary.waiting"
                    hint="Buka Persetujuan absensi"
                    :icon="UsersRoundIcon"
                    href="/attendance/approvals"
                />
            </Stats>
        </div>

        <Tabs default-value="day" class="gap-4">
            <TabsList data-tour="tab" class="h-auto! max-w-full flex-wrap justify-start">
                <TabsTrigger value="day" class="h-8 flex-none px-3">Harian</TabsTrigger>
                <TabsTrigger value="recap" class="h-8 flex-none px-3">Rekap bulanan</TabsTrigger>
                <TabsTrigger value="coverage" class="h-8 flex-none px-3">Cakupan jadwal</TabsTrigger>
                <TabsTrigger value="branches" class="h-8 flex-none px-3">Per cabang</TabsTrigger>
                <TabsTrigger value="exceptions" class="h-8 flex-none px-3">
                    Pengecualian ({{ exceptions.length }})
                </TabsTrigger>
                <TabsTrigger value="anomalies" class="h-8 flex-none px-3">
                    Anomali lokasi ({{ anomalies.length }})
                </TabsTrigger>
            </TabsList>

            <TabsContent value="day">
                <p v-if="!rows.length" class="text-sm text-muted-foreground">
                    Tidak ada jadwal atau absen pada tanggal ini.
                </p>
                <div v-else class="rounded-lg border">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Karyawan</TableHead>
                                <TableHead>Jadwal</TableHead>
                                <TableHead>Masuk</TableHead>
                                <TableHead>Pulang</TableHead>
                                <TableHead>Status</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="(row, index) in rows" :key="`${row.employee_id}-${index}`">
                                <TableCell class="font-medium">
                                    {{ row.name }}
                                    <span class="block text-xs font-normal text-muted-foreground">
                                        {{ row.department ?? '—' }}
                                    </span>
                                </TableCell>
                                <TableCell>{{ row.day_off ? 'Libur' : (row.shift ?? 'Di luar jadwal') }}</TableCell>
                                <TableCell>{{ row.clock_in ?? '—' }}</TableCell>
                                <TableCell>{{ row.clock_out ?? '—' }}</TableCell>
                                <TableCell>
                                    <div class="flex flex-wrap gap-1">
                                        <Badge v-if="row.overdue" variant="destructive">Belum masuk</Badge>
                                        <Badge v-else :variant="sessionTones[row.status]">
                                            {{ sessionLabels[row.status] }}
                                        </Badge>
                                        <Badge v-if="row.half_leave" variant="secondary">
                                            {{ halfLeaveLabels[row.half_leave] }}
                                        </Badge>
                                        <Badge v-if="row.late_minutes" variant="destructive">
                                            Terlambat {{ row.late_minutes }} mnt
                                        </Badge>
                                        <Badge v-if="row.early_minutes" variant="destructive">
                                            Pulang cepat {{ row.early_minutes }} mnt
                                        </Badge>
                                    </div>
                                </TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </div>
            </TabsContent>

            <TabsContent value="recap" class="flex flex-col gap-4">
                <div class="flex flex-wrap items-center justify-between gap-3">
                    <OptionSelect
                        class="w-full sm:w-56"
                        aria-label="Bulan rekap"
                        :model-value="filters.month"
                        :options="monthOptions"
                        @update:model-value="apply({ month: $event })"
                    />
                    <Button v-if="recap.length" as-child variant="outline">
                        <a :href="recapAddress()">
                            <DownloadIcon aria-hidden="true" />
                            Unduh Excel
                        </a>
                    </Button>
                </div>
                <p v-if="!recap.length" class="text-sm text-muted-foreground">Belum ada data pada bulan ini.</p>
                <div v-else class="rounded-lg border">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Karyawan</TableHead>
                                <TableHead>Hari hadir</TableHead>
                                <TableHead>Hari terlambat</TableHead>
                                <TableHead>Menit terlambat</TableHead>
                                <TableHead>Menit pulang cepat</TableHead>
                                <TableHead>Pengecualian</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="one in recap" :key="one.number">
                                <TableCell class="font-medium">
                                    {{ one.name }}
                                    <span class="block text-xs font-normal text-muted-foreground">{{
                                        one.number
                                    }}</span>
                                </TableCell>
                                <TableCell class="tabular-nums">{{ one.days_present }}</TableCell>
                                <TableCell class="tabular-nums">{{ one.late_days }}</TableCell>
                                <TableCell class="tabular-nums">{{ one.late_minutes }}</TableCell>
                                <TableCell class="tabular-nums">{{ one.early_minutes }}</TableCell>
                                <TableCell class="tabular-nums">{{ one.exceptions }}</TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </div>
            </TabsContent>

            <TabsContent value="coverage" class="flex flex-col gap-4">
                <OptionSelect
                    class="w-full sm:w-56"
                    aria-label="Bulan cakupan"
                    :model-value="filters.month"
                    :options="monthOptions"
                    @update:model-value="apply({ month: $event })"
                />
                <ReportCoverage :days="coverage" />
            </TabsContent>

            <TabsContent value="branches" class="flex flex-col gap-4">
                <OptionSelect
                    class="w-full sm:w-56"
                    aria-label="Bulan perbandingan"
                    :model-value="filters.month"
                    :options="monthOptions"
                    @update:model-value="apply({ month: $event })"
                />
                <ReportBranches :branches="branches" />
            </TabsContent>

            <TabsContent value="exceptions">
                <p v-if="!exceptions.length" class="text-sm text-muted-foreground">
                    Tidak ada pengecualian dalam 31 hari terakhir.
                </p>
                <ul v-else class="divide-y rounded-lg border">
                    <li
                        v-for="(one, index) in exceptions"
                        :key="`${one.employee_id}-${one.date}-${index}`"
                        class="flex flex-wrap items-center justify-between gap-2 px-4 py-3"
                    >
                        <div class="min-w-0">
                            <p class="font-medium break-words">{{ one.name }}</p>
                            <p class="text-sm text-muted-foreground">
                                {{ formatDay(one.date) }} · {{ one.shift ?? 'Di luar jadwal' }}
                            </p>
                        </div>
                        <div class="flex items-center gap-2">
                            <Badge :variant="sessionTones[one.status]">{{ sessionLabels[one.status] }}</Badge>
                            <span class="text-sm text-muted-foreground">
                                {{ one.age_days ? `${one.age_days} hari lalu` : 'Hari ini' }}
                            </span>
                        </div>
                    </li>
                </ul>
            </TabsContent>

            <TabsContent value="anomalies">
                <p v-if="!anomalies.length" class="text-sm text-muted-foreground">
                    Tidak ada anomali lokasi pada bulan yang dipilih.
                </p>
                <ul v-else class="divide-y rounded-lg border">
                    <li v-for="one in anomalies" :key="one.id" class="flex flex-col gap-1 px-4 py-3">
                        <p class="font-medium break-words">{{ one.employee }}</p>
                        <p class="text-sm text-muted-foreground">
                            {{ one.direction === 'in' ? 'Masuk' : 'Pulang' }} · {{ formatDay(one.at.slice(0, 10)) }}
                            {{ one.at.slice(11) }} · {{ one.site }}
                        </p>
                        <div class="flex flex-wrap gap-2">
                            <Badge v-for="flag in flags(one)" :key="flag" variant="outline">{{ flag }}</Badge>
                        </div>
                        <p v-if="one.ip || one.wifi" class="text-sm text-muted-foreground">
                            Jaringan: {{ [one.ip, one.wifi].filter(Boolean).join(' · ') }}
                        </p>
                    </li>
                </ul>
            </TabsContent>
        </Tabs>
    </div>
</template>
