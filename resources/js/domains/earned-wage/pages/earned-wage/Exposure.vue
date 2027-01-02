<script setup lang="ts">
import { DownloadIcon, GaugeIcon, TriangleAlertIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatMonth, formatRupiah } from '@/shared/lib/format';
import { earnedWageRoutes } from '../../api/routes';
import WithdrawalTable from '../../components/WithdrawalTable.vue';
import { NOT_A_PROVIDER } from '../../schemas/labels';
import type { Exposure } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { nameApp } = useAppName();

defineProps<{ tenant: string; exposure: Exposure }>();

const guide = {
    id: 'earned-wage-exposure',
    tour: [
        {
            target: 'ringkasan',
            title: 'Eksposur',
            text: 'Berapa yang sudah dicairkan penyedia dan belum dipotong dari gaji, yang hasilnya belum diketahui, dan potongan yang gagal.',
        },
        {
            target: 'rincian',
            title: 'Per periode dan per karyawan',
            text: 'Yang belum dipotong dikelompokkan menurut periode payroll dan menurut karyawan.',
        },
        {
            target: 'unduh',
            title: 'Unduh CSV',
            text: 'Berkas yang sama untuk Finance, aman dibuka di lembar kerja.',
        },
    ],
    steps: [
        'Eksposur adalah uang yang sudah keluar lewat penyedia tetapi belum kembali lewat potongan gaji.',
        'Penarikan yang hasilnya belum diketahui dihitung terpisah; jumlahnya bisa menjadi eksposur bila ternyata dibayarkan.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Eksposur penarikan upah"
        description="Yang sudah dicairkan lewat penarikan upah lebih awal dan belum dipotong dari gaji."
    >
        <template #actions>
            <Button as-child variant="outline" data-tour="unduh">
                <a :href="earnedWageRoutes.exposureExport" download>
                    <DownloadIcon aria-hidden="true" />
                    Unduh CSV
                </a>
            </Button>
        </template>
    </PageHeader>

    <Notice tone="info" class="mb-6">{{ nameApp(NOT_A_PROVIDER) }}</Notice>

    <div class="flex flex-col gap-6">
        <Stats data-tour="ringkasan">
            <Stat
                label="Belum dipotong"
                :value="formatRupiah(exposure.outstanding)"
                hint="Dibayarkan penyedia, belum kembali lewat gaji"
                :icon="GaugeIcon"
            />
            <Stat
                label="Hasil belum diketahui"
                :value="formatRupiah(exposure.in_doubt)"
                hint="Belum dipotong dan belum dihitung di atas"
                :icon="TriangleAlertIcon"
                :tone="exposure.in_doubt ? 'warning' : 'default'"
            />
            <Stat
                label="Potongan gagal"
                :value="exposure.failed_repayments"
                hint="Ditangani di halaman periode payroll"
                :icon="TriangleAlertIcon"
                :tone="exposure.failed_repayments ? 'warning' : 'default'"
            />
        </Stats>

        <div class="grid items-start gap-6 xl:grid-cols-2" data-tour="rincian">
            <Card>
                <CardHeader>
                    <h2 class="text-base font-medium">Per periode</h2>
                </CardHeader>
                <CardContent>
                    <Empty v-if="!exposure.by_period.length">
                        <EmptyHeader>
                            <EmptyMedia variant="icon"><GaugeIcon /></EmptyMedia>
                            <EmptyTitle>Tidak ada eksposur</EmptyTitle>
                            <EmptyDescription>Semua penarikan sudah dipotong dari gaji.</EmptyDescription>
                        </EmptyHeader>
                    </Empty>
                    <Table v-else>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Periode</TableHead>
                                <TableHead class="text-right">Penarikan</TableHead>
                                <TableHead class="text-right">Belum dipotong</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="one in exposure.by_period" :key="one.key">
                                <TableCell>{{ formatMonth(one.key) }}</TableCell>
                                <TableCell class="text-right tabular-nums">{{ one.withdrawals }}</TableCell>
                                <TableCell class="text-right tabular-nums">{{ formatRupiah(one.owed) }}</TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <h2 class="text-base font-medium">Per karyawan</h2>
                    <CardDescription>Yang terbesar paling atas.</CardDescription>
                </CardHeader>
                <CardContent>
                    <p v-if="!exposure.by_employee.length" class="text-sm text-muted-foreground">
                        Tidak ada karyawan dengan penarikan yang belum dipotong.
                    </p>
                    <Table v-else>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Karyawan</TableHead>
                                <TableHead class="text-right">Penarikan</TableHead>
                                <TableHead class="text-right">Belum dipotong</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="one in exposure.by_employee" :key="one.key">
                                <TableCell>{{ one.name }}</TableCell>
                                <TableCell class="text-right tabular-nums">{{ one.withdrawals }}</TableCell>
                                <TableCell class="text-right tabular-nums">{{ formatRupiah(one.owed) }}</TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>
        </div>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Perlu perhatian</h2>
                <CardDescription>Gagal, belum diketahui hasilnya, atau potongannya gagal.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!exposure.attention.length" class="text-sm text-muted-foreground">Tidak ada.</p>
                <WithdrawalTable v-else :rows="exposure.attention" show-who />
            </CardContent>
        </Card>
    </div>
</template>
