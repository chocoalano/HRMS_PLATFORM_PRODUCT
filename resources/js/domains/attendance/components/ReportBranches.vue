<script setup lang="ts">
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import type { BranchRecap } from '../types';

defineProps<{ branches: BranchRecap[] }>();
</script>

<template>
    <p v-if="!branches.length" class="text-sm text-muted-foreground">Belum ada jadwal yang sudah lewat bulan ini.</p>
    <div v-else class="rounded-lg border">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>Cabang</TableHead>
                    <TableHead>Karyawan</TableHead>
                    <TableHead>Kehadiran</TableHead>
                    <TableHead>Hadir</TableHead>
                    <TableHead>Terlambat</TableHead>
                    <TableHead>Menit terlambat</TableHead>
                    <TableHead>Tidak masuk</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="one in branches" :key="one.branch">
                    <TableCell class="font-medium">{{ one.branch }}</TableCell>
                    <TableCell class="tabular-nums">{{ one.people }}</TableCell>
                    <TableCell class="tabular-nums">{{ one.rate }}%</TableCell>
                    <TableCell class="tabular-nums">{{ one.present }} dari {{ one.due }}</TableCell>
                    <TableCell class="tabular-nums">{{ one.late }}</TableCell>
                    <TableCell class="tabular-nums">{{ one.late_minutes }}</TableCell>
                    <TableCell class="tabular-nums">{{ one.absent }}</TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </div>
</template>
