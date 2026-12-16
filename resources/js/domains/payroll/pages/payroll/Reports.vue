<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { BanknoteIcon, DownloadIcon, HandCoinsIcon, ReceiptIcon, TriangleAlertIcon } from '@lucide/vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { payrollRoutes } from '../../api/routes';
import ReadinessChecklist from '../../components/ReadinessChecklist.vue';
import { rupiah, spokenMonth, stateLabels } from '../../schemas/labels';
import type { AgingBucket, CategoryUse, PeriodFigures, Readiness } from '../../types';

const props = defineProps<{
    tenant: string;
    month: string;
    readiness: Readiness;
    periods: PeriodFigures[];
    aging: AgingBucket[];
    year: number;
    category_use: CategoryUse[];
    outstanding_advances: number;
}>();

const waiting = props.aging.reduce((sum, one) => sum + one.amount, 0);
const open = props.periods.reduce((sum, one) => sum + one.open_exceptions, 0);

const guide = {
    id: 'payroll-reports',
    tour: [
        {
            target: 'ringkasan',
            title: 'Ringkasan',
            text: 'Yang menunggu dibayar, kasbon yang belum tertagih, dan pengecualian yang terbuka.',
        },
        {
            target: 'kesiapan',
            title: 'Bulan ini',
            text: 'Apa yang masih menghalangi periode bulan ini dikunci.',
        },
        {
            target: 'periode',
            title: 'Per periode',
            text: 'Total dan komponen tiap periode, termasuk penarikan upah yang dipotong, dan berapa kali dibuka kembali.',
        },
        {
            target: 'unduh',
            title: 'Unduh CSV',
            text: 'Satu baris per karyawan per periode dan satu baris total, termasuk penarikan upah yang dipotong.',
        },
        {
            target: 'umur',
            title: 'Umur klaim',
            text: 'Reimbursement yang disetujui tetapi belum dibayar, menurut lamanya.',
        },
    ],
    steps: [
        'Buka periode dari tabel untuk melihat rinciannya.',
        'Kolom Penarikan upah adalah yang dipotong dari gaji untuk penarikan lebih awal; angkanya sama dengan baris di rincian periode.',
        'Unduh CSV memuat 12 periode terakhir: satu baris per karyawan dan satu baris total tiap periode.',
        'Klaim yang menunggu lama biasanya menunggu periode yang belum dikunci.',
        'Angka di sini dari periode yang sudah disusun; periode yang belum disusun tidak tampil.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Laporan payroll"
        description="Periode yang sudah disusun, apa yang menunggu dibayar, dan pengecualian yang belum selesai."
    />

    <div class="flex flex-col gap-6">
        <Stats data-tour="ringkasan">
            <Stat
                label="Reimbursement menunggu"
                :value="rupiah(waiting)"
                hint="Disetujui, belum dibayar"
                :icon="ReceiptIcon"
            />
            <Stat
                label="Kasbon belum tertagih"
                :value="rupiah(outstanding_advances)"
                hint="Sisa seluruh karyawan"
                :icon="HandCoinsIcon"
            />
            <Stat
                label="Pengecualian terbuka"
                :value="open"
                hint="Belum diselesaikan"
                :icon="TriangleAlertIcon"
                :tone="open ? 'warning' : 'default'"
            />
        </Stats>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">{{ spokenMonth(month) }}</h2>
                <CardDescription>Kesiapan periode bulan ini.</CardDescription>
            </CardHeader>
            <CardContent>
                <ReadinessChecklist :readiness="readiness" />
                <Link :href="payrollRoutes.cutoff(month)" class="mt-3 inline-block text-sm underline">
                    Buka periode ini
                </Link>
            </CardContent>
        </Card>

        <Card data-tour="periode">
            <CardHeader>
                <div class="flex flex-wrap items-center justify-between gap-3">
                    <h2 class="text-base font-medium">Periode</h2>
                    <Button v-if="periods.length" as-child variant="outline" data-tour="unduh">
                        <a :href="payrollRoutes.reportFile" download>
                            <DownloadIcon aria-hidden="true" />
                            Unduh CSV
                        </a>
                    </Button>
                </div>
                <CardDescription>12 periode terakhir. Potongan ditampilkan bertanda minus.</CardDescription>
            </CardHeader>
            <CardContent>
                <Empty v-if="!periods.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><BanknoteIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada periode</EmptyTitle>
                        <EmptyDescription>Periode yang disusun dari halaman simulasi tampil di sini.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Periode</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead class="text-right">Karyawan</TableHead>
                            <TableHead class="text-right">Lembur</TableHead>
                            <TableHead class="text-right">Reimbursement</TableHead>
                            <TableHead class="text-right">Kasbon</TableHead>
                            <TableHead class="text-right">Penarikan upah</TableHead>
                            <TableHead class="text-right">Total</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in periods" :key="one.period">
                            <TableCell>
                                <Link :href="payrollRoutes.cutoff(one.period)" class="underline">
                                    {{ spokenMonth(one.period) }}
                                </Link>
                            </TableCell>
                            <TableCell>
                                <Badge variant="outline">{{ stateLabels[one.state] }}</Badge>
                                <span v-if="one.reopened" class="block text-xs text-muted-foreground">
                                    Dibuka kembali {{ one.reopened }}×
                                </span>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">{{ one.employees }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{ rupiah(one.overtime) }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{ rupiah(one.reimbursement) }}</TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ one.cash_advance ? `−${rupiah(-one.cash_advance)}` : '–' }}
                            </TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ one.ewa ? `−${rupiah(-one.ewa)}` : '–' }}
                            </TableCell>
                            <TableCell class="text-right font-medium tabular-nums">{{ rupiah(one.total) }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <div class="grid items-start gap-6 lg:grid-cols-2">
            <Card data-tour="umur">
                <CardHeader>
                    <h2 class="text-base font-medium">Umur reimbursement menunggu</h2>
                </CardHeader>
                <CardContent>
                    <ul class="divide-y">
                        <li v-for="one in aging" :key="one.label" class="flex justify-between gap-3 py-2 text-sm">
                            <span>{{ one.label }}</span>
                            <span class="tabular-nums">{{ one.count }} klaim · {{ rupiah(one.amount) }}</span>
                        </li>
                    </ul>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <h2 class="text-base font-medium">Pemakaian kategori {{ year }}</h2>
                    <CardDescription>Reimbursement dibayar tahun ini menurut kategori.</CardDescription>
                </CardHeader>
                <CardContent>
                    <p v-if="!category_use.length" class="text-sm text-muted-foreground">Belum ada pemakaian.</p>
                    <ul v-else class="divide-y">
                        <li v-for="one in category_use" :key="one.name" class="flex justify-between gap-3 py-2 text-sm">
                            <span>{{ one.name }}</span>
                            <span class="tabular-nums">
                                {{ rupiah(one.used)
                                }}<template v-if="one.per_year"> dari {{ rupiah(one.per_year) }}</template>
                            </span>
                        </li>
                    </ul>
                </CardContent>
            </Card>
        </div>
    </div>
</template>
