<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { CircleCheckIcon, RefreshCwIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDay, formatRupiah } from '@/shared/lib/format';
import { earnedWageRoutes } from '../../api/routes';
import WithdrawalTable from '../../components/WithdrawalTable.vue';
import { useExceptions } from '../../composables/useEarnedWage';
import { attentionOf, NOT_A_PROVIDER, statusLabels, statusTones } from '../../schemas/labels';
import type { Withdrawal } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { nameApp } = useAppName();

const props = defineProps<{ tenant: string; waiting: Withdrawal[]; closed: Withdrawal[] }>();

const { asking, refresh } = useExceptions(props.tenant);
const refused = () => (asking.errors as Record<string, string | undefined>).withdrawal;

const guide = {
    id: 'earned-wage-exceptions',
    tour: [
        {
            target: 'menunggu',
            title: 'Perlu ditangani',
            text: 'Penarikan yang tidak dibayarkan atau yang hasilnya belum diketahui. Buka satu untuk menanyakan, mencatat hasil, atau menutupnya.',
        },
        {
            target: 'selesai',
            title: 'Sudah ditutup',
            text: 'Yang sudah ditangani, dengan catatannya di rincian.',
        },
    ],
    steps: [
        'Hasil yang belum diketahui diperiksa ke penyedia sebelum apa pun dikirim ulang.',
        'Penarikan yang tidak diketahui hasilnya tidak dipotong dari gaji dan membuat periode payroll berstatus peringatan.',
        'Potongan gaji yang gagal ada di halaman periode payroll, bukan di sini.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Antrean penarikan upah"
        description="Penarikan upah lebih awal yang gagal atau belum jelas hasilnya."
    />

    <Notice tone="info" class="mb-6">{{ nameApp(NOT_A_PROVIDER) }}</Notice>
    <Notice v-if="refused()" tone="danger" class="mb-6">{{ refused() }}</Notice>

    <div class="flex flex-col gap-6">
        <Card data-tour="menunggu">
            <CardHeader>
                <h2 class="text-base font-medium">Perlu ditangani</h2>
                <CardDescription>Tetap di antrean ini sampai ada yang menutupnya.</CardDescription>
            </CardHeader>
            <CardContent>
                <Empty v-if="!waiting.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><CircleCheckIcon /></EmptyMedia>
                        <EmptyTitle>Tidak ada yang menunggu</EmptyTitle>
                        <EmptyDescription>
                            Penarikan yang gagal atau belum jelas hasilnya tampil di sini.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead class="text-right">Jumlah</TableHead>
                            <TableHead>Keadaan</TableHead>
                            <TableHead><span class="sr-only">Tindakan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in waiting" :key="one.id">
                            <TableCell>
                                <Link :href="earnedWageRoutes.withdrawal(one.id)" class="font-medium underline">
                                    {{ one.who ?? '-' }}
                                </Link>
                                <span class="block text-xs text-muted-foreground">
                                    {{ one.number }} · {{ formatDay(one.requested_on) }}
                                </span>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">{{ formatRupiah(one.amount) }}</TableCell>
                            <TableCell class="max-w-md whitespace-normal">
                                <Badge :variant="statusTones[one.status]">{{ statusLabels[one.status] }}</Badge>
                                <span class="block text-xs text-muted-foreground">{{ attentionOf(one.status) }}</span>
                                <span v-if="one.last_error" class="block text-xs text-muted-foreground">
                                    {{ one.last_error }}
                                </span>
                            </TableCell>
                            <TableCell class="text-right">
                                <Button
                                    v-if="one.status === 'unknown'"
                                    size="sm"
                                    variant="outline"
                                    :disabled="asking.processing"
                                    @click="refresh(one.id)"
                                >
                                    <RefreshCwIcon aria-hidden="true" />
                                    Tanya lagi
                                </Button>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card data-tour="selesai">
            <CardHeader>
                <h2 class="text-base font-medium">Sudah ditutup</h2>
                <CardDescription>Lima puluh yang terakhir.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!closed.length" class="text-sm text-muted-foreground">Belum ada yang ditutup.</p>
                <WithdrawalTable v-else :rows="closed" show-who />
            </CardContent>
        </Card>
    </div>
</template>
