<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { computed } from 'vue';

import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDay, formatMonth, formatNumber, monthChoices } from '@/shared/lib/format';
import { overtimeRoutes } from '../api/routes';
import type { OvertimeSummary } from '../types';

const props = defineProps<{ month: string; summary: OvertimeSummary }>();

const months = computed(() => monthChoices(props.month));
const show = (month: string) =>
    router.get(overtimeRoutes.mine, { month }, { preserveState: true, preserveScroll: true, replace: true });

/** Asked and worked time is told in hours and minutes, as it was entered. */
function spent(minutes: number): string {
    const hours = Math.floor(minutes / 60);
    const rest = minutes % 60;

    return [hours ? `${hours} jam` : '', rest || !hours ? `${rest} menit` : ''].filter(Boolean).join(' ');
}
</script>

<template>
    <Card>
        <CardHeader class="flex flex-wrap items-start justify-between gap-3">
            <div class="flex flex-col gap-1.5">
                <h2 class="text-base font-medium">Ringkasan jam lembur</h2>
                <CardDescription>
                    Jam yang dibayar menurut absensi, {{ formatMonth(month) }}. Jam hitung sudah dikalikan tarifnya.
                </CardDescription>
            </div>
            <OptionSelect
                class="w-full sm:w-56"
                aria-label="Bulan ringkasan"
                :model-value="month"
                :options="months"
                @update:model-value="show"
            />
        </CardHeader>
        <CardContent class="flex flex-col gap-6">
            <p v-if="!summary.people.length" class="text-sm text-muted-foreground">
                Belum ada lembur yang dibayar pada bulan ini.
            </p>
            <div v-else class="grid items-start gap-6 xl:grid-cols-2">
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead>Lembur</TableHead>
                            <TableHead>Jam hitung</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="(one, index) in summary.people" :key="index">
                            <TableCell class="font-medium">
                                {{ one.name }}
                                <span class="block text-xs font-normal text-muted-foreground">
                                    {{ one.department }}
                                </span>
                            </TableCell>
                            <TableCell class="tabular-nums">{{ spent(one.minutes) }}</TableCell>
                            <TableCell class="tabular-nums">{{ formatNumber(one.multiplied_hours) }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Departemen</TableHead>
                            <TableHead>Lembur</TableHead>
                            <TableHead>Jam hitung</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in summary.departments" :key="one.department">
                            <TableCell class="font-medium">{{ one.department }}</TableCell>
                            <TableCell class="tabular-nums">{{ spent(one.minutes) }}</TableCell>
                            <TableCell class="tabular-nums">{{ formatNumber(one.multiplied_hours) }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </div>

            <section class="flex flex-col gap-2">
                <h3 class="text-sm font-medium">Kerja melebihi shift tanpa pengajuan</h3>
                <p v-if="!summary.unasked.length" class="text-sm text-muted-foreground">
                    Tidak ada kerja di luar shift yang belum diajukan.
                </p>
                <ul v-else class="divide-y rounded-lg border">
                    <li
                        v-for="(one, index) in summary.unasked"
                        :key="index"
                        class="flex flex-wrap items-center justify-between gap-2 px-4 py-3 text-sm"
                    >
                        <p class="font-medium break-words">{{ one.name }}</p>
                        <p class="text-muted-foreground">{{ formatDay(one.date) }} · {{ spent(one.minutes) }}</p>
                    </li>
                </ul>
            </section>
        </CardContent>
    </Card>
</template>
