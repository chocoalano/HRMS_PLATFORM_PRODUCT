<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { BanknoteIcon, CalendarMinusIcon, ClockIcon, DownloadIcon, LockIcon, UsersIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDate, formatNumber } from '@/shared/lib/format';
import { payrollRoutes } from '../api/routes';
import { chooseMonth } from '../composables/usePayroll';
import { monthChoices, rupiah } from '../schemas/labels';
import type { PayRow } from '../types';

const props = defineProps<{
    month: string;
    from: string;
    to: string;
    warnings: string[];
    rows: PayRow[];
}>();

const months = computed(() => monthChoices(props.month));
const sum = (pick: (row: PayRow) => number) => props.rows.reduce((total, row) => total + pick(row), 0);
const total = computed(() => sum((row) => row.total));
const overtime = computed(() => sum((row) => row.overtime_pay));
const deduction = computed(() => sum((row) => row.unpaid_deduction));
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex flex-wrap items-center justify-between gap-3">
            <div class="flex flex-wrap items-center gap-3" data-tour="bulan">
                <OptionSelect
                    class="w-48 bg-background"
                    aria-label="Bulan periode"
                    :model-value="month"
                    :options="months"
                    @update:model-value="chooseMonth"
                />
                <p class="text-sm text-muted-foreground">Periode {{ formatDate(from) }} – {{ formatDate(to) }}</p>
            </div>
            <Button as-child variant="outline">
                <Link :href="payrollRoutes.cutoff(month)">
                    <LockIcon aria-hidden="true" />
                    Periode &amp; penguncian
                </Link>
            </Button>
            <Button v-if="rows.length" as-child variant="outline">
                <a :href="payrollRoutes.export(month)" download>
                    <DownloadIcon aria-hidden="true" />
                    Unduh CSV
                </a>
            </Button>
        </div>

        <Notice v-if="warnings.length" tone="warning" data-tour="peringatan">
            <p class="font-medium">Selesaikan dulu sebelum angka ini dipakai:</p>
            <ul class="list-disc pl-5">
                <li v-for="warning in warnings" :key="warning">{{ warning }}</li>
            </ul>
        </Notice>

        <Stats data-tour="ringkasan">
            <Stat label="Total simulasi" :value="rupiah(total)" hint="Sebelum pajak dan BPJS" :icon="BanknoteIcon" />
            <Stat label="Upah lembur" :value="rupiah(overtime)" hint="Dari lembur yang disetujui" :icon="ClockIcon" />
            <Stat
                label="Potongan tanpa upah"
                :value="rupiah(deduction)"
                hint="Dari cuti tanpa upah"
                :icon="CalendarMinusIcon"
            />
            <Stat label="Karyawan dihitung" :value="rows.length" hint="Yang gajinya sudah diisi" :icon="UsersIcon" />
        </Stats>

        <Card data-tour="rincian">
            <CardHeader>
                <h2 class="text-base font-medium">Rincian per karyawan</h2>
                <CardDescription>
                    Ini simulasi, bukan slip gaji: PPh 21, BPJS, dan THR belum dihitung, dan tidak ada pembayaran.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <Empty v-if="!rows.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><BanknoteIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada yang bisa dihitung</EmptyTitle>
                        <EmptyDescription>
                            Isi gaji karyawan di tab Gaji karyawan, dengan tanggal berlaku sebelum akhir periode.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead>Hari dibayar</TableHead>
                            <TableHead class="text-right">Upah</TableHead>
                            <TableHead class="text-right">Potongan</TableHead>
                            <TableHead class="text-right">Lembur</TableHead>
                            <TableHead class="text-right">Total</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="row in rows" :key="row.employee_id">
                            <TableCell>
                                {{ row.name }}
                                <span class="block text-xs text-muted-foreground">
                                    {{ row.number }}<template v-if="row.grade"> · {{ row.grade }}</template>
                                </span>
                            </TableCell>
                            <TableCell class="tabular-nums">
                                {{ row.paid_days }} dari {{ row.working_days }}
                                <span v-if="row.unpaid_days" class="block text-xs text-muted-foreground">
                                    {{ row.unpaid_days }} tanpa upah
                                </span>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">{{ rupiah(row.base_pay) }}</TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ row.unpaid_deduction ? `−${rupiah(row.unpaid_deduction)}` : '–' }}
                            </TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ row.overtime_pay ? rupiah(row.overtime_pay) : '–' }}
                                <span v-if="row.overtime_hours" class="block text-xs text-muted-foreground">
                                    {{
                                        formatNumber(row.overtime_hours, {
                                            maximumFractionDigits: 2,
                                        })
                                    }}
                                    jam setara
                                </span>
                            </TableCell>
                            <TableCell class="text-right font-medium tabular-nums">{{ rupiah(row.total) }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>
</template>
