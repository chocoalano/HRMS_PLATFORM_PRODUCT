<script setup lang="ts">
import { Link } from '@inertiajs/vue3';

import { Badge } from '@/shared/components/ui/badge';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDay, formatMonth, formatRupiah } from '@/shared/lib/format';
import { earnedWageRoutes } from '../api/routes';
import { repaymentOf, statusLabels, statusTones } from '../schemas/labels';
import type { Withdrawal } from '../types';

defineProps<{ rows: Withdrawal[]; showWho?: boolean }>();
</script>

<template>
    <Table>
        <TableHeader>
            <TableRow>
                <TableHead v-if="showWho">Karyawan</TableHead>
                <TableHead>Tanggal</TableHead>
                <TableHead class="text-right">Jumlah</TableHead>
                <TableHead>Status</TableHead>
                <TableHead>Pemotongan</TableHead>
            </TableRow>
        </TableHeader>
        <TableBody>
            <TableRow v-for="one in rows" :key="one.id">
                <TableCell v-if="showWho">
                    <span class="font-medium">{{ one.who ?? '-' }}</span>
                    <span v-if="one.number" class="block text-xs text-muted-foreground">{{ one.number }}</span>
                </TableCell>
                <TableCell>
                    <Link :href="earnedWageRoutes.withdrawal(one.id)" class="underline">
                        {{ formatDay(one.requested_on) }}
                    </Link>
                </TableCell>
                <TableCell class="text-right tabular-nums">
                    {{ formatRupiah(one.amount) }}
                    <span v-if="one.fee" class="block text-xs text-muted-foreground">
                        biaya {{ formatRupiah(one.fee) }}
                    </span>
                </TableCell>
                <TableCell>
                    <Badge :variant="statusTones[one.status]">{{ statusLabels[one.status] }}</Badge>
                </TableCell>
                <TableCell class="text-sm">
                    {{ repaymentOf(one) }}
                    <span class="block text-xs text-muted-foreground">{{ formatMonth(one.period) }}</span>
                </TableCell>
            </TableRow>
        </TableBody>
    </Table>
</template>
