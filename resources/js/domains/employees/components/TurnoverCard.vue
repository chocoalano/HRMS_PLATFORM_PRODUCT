<script setup lang="ts">
import { computed } from 'vue';

import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatMonth, formatNumber } from '@/shared/lib/format';
import type { TurnoverMonth } from '../types';

const props = defineProps<{ months: TurnoverMonth[] }>();

const newestFirst = computed(() => [...props.months].reverse());
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Masuk dan keluar</h2>
            <CardDescription>Dua belas bulan terakhir. Jumlah karyawan dihitung pada akhir bulan.</CardDescription>
        </CardHeader>
        <CardContent>
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>Bulan</TableHead>
                        <TableHead>Masuk</TableHead>
                        <TableHead>Keluar</TableHead>
                        <TableHead>Jumlah karyawan</TableHead>
                        <TableHead>Tingkat keluar</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="one in newestFirst" :key="one.month">
                        <TableCell class="font-medium">{{ formatMonth(one.month) }}</TableCell>
                        <TableCell class="tabular-nums">{{ one.joined }}</TableCell>
                        <TableCell class="tabular-nums">{{ one.left }}</TableCell>
                        <TableCell class="tabular-nums">{{ one.headcount }}</TableCell>
                        <TableCell class="tabular-nums">{{ formatNumber(one.rate) }}%</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </CardContent>
    </Card>
</template>
