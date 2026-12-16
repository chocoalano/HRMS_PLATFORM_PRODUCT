<script setup lang="ts">
import { BanknoteIcon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { componentLabels, rupiah } from '../schemas/labels';
import type { EmployeeLines } from '../types';

defineProps<{ employees: EmployeeLines[] }>();
</script>

<template>
    <Empty v-if="!employees.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><BanknoteIcon /></EmptyMedia>
            <EmptyTitle>Belum ada rincian</EmptyTitle>
            <EmptyDescription>Susun pratinjau untuk melihat apa yang masuk ke periode ini.</EmptyDescription>
        </EmptyHeader>
    </Empty>
    <Table v-else>
        <TableHeader>
            <TableRow>
                <TableHead>Karyawan</TableHead>
                <TableHead>Komponen dan jumlahnya</TableHead>
                <TableHead class="text-right">Bersih</TableHead>
            </TableRow>
        </TableHeader>
        <TableBody>
            <TableRow v-for="one in employees" :key="one.employee_id">
                <TableCell class="align-top">
                    {{ one.name }}
                    <span class="block text-xs text-muted-foreground">{{ one.number }}</span>
                </TableCell>
                <TableCell>
                    <ul class="flex flex-col gap-2">
                        <!-- The amount sits on the line it belongs to, so a long detail never pushes it out of line. -->
                        <li
                            v-for="(line, at) in one.lines"
                            :key="at"
                            class="flex items-start justify-between gap-4 text-sm"
                        >
                            <span class="min-w-0">
                                {{ componentLabels[line.component] }}
                                <Badge v-if="line.taxable" variant="outline" class="ml-1">Kena pajak</Badge>
                                <span v-if="line.detail" class="block text-xs text-wrap text-muted-foreground">{{
                                    line.detail
                                }}</span>
                            </span>
                            <span class="shrink-0 tabular-nums">
                                <template
                                    v-if="
                                        line.component === 'employer_contribution' || line.component === 'loan_benefit'
                                    "
                                >
                                    info {{ rupiah(line.memo) }}
                                </template>
                                <template v-else>
                                    {{ line.amount < 0 ? `−${rupiah(-line.amount)}` : rupiah(line.amount) }}
                                </template>
                            </span>
                        </li>
                    </ul>
                </TableCell>
                <TableCell class="text-right align-top font-medium tabular-nums whitespace-nowrap">{{
                    rupiah(one.net)
                }}</TableCell>
            </TableRow>
        </TableBody>
    </Table>
</template>
