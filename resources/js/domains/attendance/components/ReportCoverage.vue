<script setup lang="ts">
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDay } from '@/shared/lib/format';
import type { Coverage } from '../types';

const props = defineProps<{ days: Coverage[] }>();

const gaps = computed(() => props.days.filter((day) => day.unscheduled > 0).length);
</script>

<template>
    <div class="flex flex-col gap-4">
        <Notice v-if="gaps" tone="warning">
            {{ gaps }} hari punya karyawan tanpa jadwal. Isi di halaman Jadwal shift.
        </Notice>
        <Notice v-else tone="info">Semua hari bulan ini sudah terjadwal.</Notice>
        <div class="rounded-lg border">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>Tanggal</TableHead>
                        <TableHead>Karyawan</TableHead>
                        <TableHead>Terjadwal</TableHead>
                        <TableHead>Libur</TableHead>
                        <TableHead>Tanpa jadwal</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="day in days" :key="day.date">
                        <TableCell class="font-medium">{{ formatDay(day.date) }}</TableCell>
                        <TableCell class="tabular-nums">{{ day.people }}</TableCell>
                        <TableCell class="tabular-nums">{{ day.scheduled }}</TableCell>
                        <TableCell class="tabular-nums">{{ day.off }}</TableCell>
                        <TableCell class="tabular-nums">
                            <Badge v-if="day.unscheduled" variant="destructive">{{ day.unscheduled }}</Badge>
                            <template v-else>0</template>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </div>
    </div>
</template>
