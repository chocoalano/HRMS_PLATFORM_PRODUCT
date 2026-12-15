<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { AlertTriangleIcon, NetworkIcon, UserXIcon, UsersIcon } from '@lucide/vue';
import { computed } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDate } from '@/shared/lib/format';
import { organizationRoutes } from '../../api/routes';
import RouteSteps from '../../components/RouteSteps.vue';
import { problemLabels, usePeople } from '../../composables/usePeople';
import type { Person, Position, Route, RouteProblem } from '../../types';

const props = defineProps<{
    date: string;
    people: Person[];
    positions: Position[];
    spans: { manager_id: number; direct: number }[];
    matrix: { employee_id: number; manager_id: number }[];
    exceptions: { employee_id: number; problems: RouteProblem[] }[];
    outside: number[];
    has_lines: boolean;
    route: (Route & { employee_id: number }) | null;
}>();

const { name, choices } = usePeople(() => props.people);

const vacancies = computed(() =>
    props.positions.reduce((sum, one) => sum + Math.max((one.quota ?? one.people) - one.people, 0), 0),
);
const subjects = computed(() => [{ value: '', label: 'Pilih karyawan' }, ...choices.value]);

function show(date: string, employee: string) {
    router.get(
        organizationRoutes.reports,
        { ...(date ? { date } : {}), ...(employee ? { employee } : {}) },
        { preserveScroll: true },
    );
}

const guide = {
    id: 'laporan-organisasi',
    tour: [
        {
            target: 'rute',
            title: 'Coba rute persetujuan',
            text: 'Pilih seorang karyawan untuk melihat siapa saja yang akan menyetujui.',
        },
        {
            target: 'masalah',
            title: 'Periksa ini dulu',
            text: 'Karyawan yang permintaannya akan tertahan karena atasan atau akunnya belum lengkap.',
        },
        { target: 'lowongan', title: 'Isi dan lowongan', text: 'Kuota tiap jabatan dibanding yang sudah terisi.' },
    ],
    steps: [
        'Pilih tanggal: rentang kendali, garis matriks, dan rute persetujuan dihitung menurut susunan hari itu.',
        'Periksa "Rute bermasalah" dan lengkapi garis atasan atau akun sebelum permintaan karyawan tertahan.',
        'Coba rute satu karyawan untuk melihat siapa saja yang akan menyetujui.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Laporan organisasi" :description="`Keadaan per ${formatDate(date)}.`">
        <template #actions>
            <DatePicker
                id="report-date"
                :model-value="date"
                @update:model-value="(value) => show(value, route?.employee_id.toString() ?? '')"
            />
        </template>
    </PageHeader>

    <Stats class="mb-6">
        <Stat label="Karyawan" :value="people.length" hint="Masih bekerja" :icon="UsersIcon" />
        <Stat label="Atasan" :value="spans.length" hint="Punya bawahan langsung" :icon="NetworkIcon" />
        <Stat label="Lowongan" :value="vacancies" hint="Kuota jabatan yang belum terisi" :icon="UserXIcon" />
        <Stat
            label="Rute bermasalah"
            :value="exceptions.length"
            :hint="has_lines ? 'Persetujuannya bisa tertahan' : 'Belum ada garis atasan'"
            :icon="AlertTriangleIcon"
            :tone="exceptions.length ? 'warning' : 'default'"
        />
    </Stats>

    <div class="grid items-start gap-6 xl:grid-cols-2">
        <Card data-tour="rute">
            <CardHeader>
                <h2 class="text-base font-medium">Coba rute persetujuan</h2>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <OptionSelect
                    id="route-employee"
                    class="w-full"
                    aria-label="Karyawan yang rutenya dicoba"
                    :model-value="route?.employee_id.toString() ?? ''"
                    :options="subjects"
                    @update:model-value="(value) => show(date, value)"
                />
                <RouteSteps v-if="route" :route="route" :people="people" />
                <p v-else class="text-sm text-muted-foreground">Pilih karyawan untuk melihat siapa yang menyetujui.</p>
            </CardContent>
        </Card>

        <Card data-tour="masalah">
            <CardHeader>
                <h2 class="text-base font-medium">Rute bermasalah</h2>
                <p class="text-sm text-muted-foreground">Pimpinan tertinggi wajar tidak punya atasan.</p>
            </CardHeader>
            <CardContent>
                <p v-if="!exceptions.length" class="text-sm text-muted-foreground">
                    {{ has_lines ? 'Semua rute persetujuan lengkap.' : 'Ajukan garis atasan di halaman Bagan atasan.' }}
                </p>
                <ul v-else class="divide-y">
                    <li v-for="one in exceptions" :key="one.employee_id" class="flex flex-wrap items-center gap-2 py-2">
                        <span class="font-medium">{{ name(one.employee_id) }}</span>
                        <Badge v-for="problem in one.problems" :key="problem" variant="outline">
                            {{ problemLabels[problem] }}
                        </Badge>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card data-tour="lowongan">
            <CardHeader>
                <h2 class="text-base font-medium">Isi dan lowongan jabatan</h2>
            </CardHeader>
            <CardContent>
                <p v-if="!positions.length" class="text-sm text-muted-foreground">
                    Belum ada jabatan. Tambahkan di halaman Struktur.
                </p>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Jabatan</TableHead>
                            <TableHead>Terisi</TableHead>
                            <TableHead>Kuota</TableHead>
                            <TableHead>Lowongan</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in positions" :key="one.id">
                            <TableCell class="font-medium">{{ one.title }}</TableCell>
                            <TableCell>{{ one.people }}</TableCell>
                            <TableCell>{{ one.quota ?? '—' }}</TableCell>
                            <TableCell>
                                {{ one.quota === null ? '—' : Math.max(one.quota - one.people, 0) }}
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Rentang kendali</h2>
                <p class="text-sm text-muted-foreground">Jumlah bawahan langsung tiap atasan.</p>
            </CardHeader>
            <CardContent>
                <p v-if="!spans.length" class="text-sm text-muted-foreground">Belum ada atasan pada tanggal ini.</p>
                <ul v-else class="divide-y">
                    <li v-for="span in spans" :key="span.manager_id" class="flex justify-between gap-2 py-2">
                        <span class="font-medium">{{ name(span.manager_id) }}</span>
                        <span class="text-sm text-muted-foreground">{{ span.direct }} orang</span>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Manajer matriks</h2>
            </CardHeader>
            <CardContent>
                <p v-if="!matrix.length" class="text-sm text-muted-foreground">Tidak ada garis matriks.</p>
                <ul v-else class="divide-y">
                    <li v-for="line in matrix" :key="`${line.employee_id}-${line.manager_id}`" class="py-2 text-sm">
                        {{ name(line.employee_id) }} juga melapor kepada {{ name(line.manager_id) }}
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Data di luar struktur</h2>
                <p class="text-sm text-muted-foreground">
                    Departemen atau jabatannya kosong, atau tidak ada di daftar struktur.
                </p>
            </CardHeader>
            <CardContent>
                <p v-if="!outside.length" class="text-sm text-muted-foreground">Semua data sesuai struktur.</p>
                <ul v-else class="flex flex-wrap gap-2">
                    <li v-for="id in outside" :key="id">
                        <Badge variant="outline">{{ name(id) }}</Badge>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
