<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { ReceiptTextIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { formatDate } from '@/shared/lib/format';
import { payrollRoutes } from '../../api/routes';
import { rupiah, spokenMonth, stateLabels } from '../../schemas/labels';
import type { Breakdown } from '../../types';

defineProps<{ tenant: string; linked: boolean; periods: Breakdown[] }>();

const guide = {
    id: 'payslips',
    tour: [
        {
            target: 'daftar',
            title: 'Periode Anda',
            text: 'Hanya periode yang sudah diserahkan ke Finance yang tampil, dan hanya bagian Anda.',
        },
    ],
    steps: [
        'Pilih periode untuk melihat dari mana angkanya.',
        'Periode yang sudah menghitung PPh 21, BPJS, dan THR berupa slip gaji yang bisa dicetak; periode lama berupa rincian upah.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Slip gaji"
        description="Slip gaji dan rincian upah Anda untuk periode yang sudah diserahkan ke Finance."
    />

    <Notice v-if="!linked" tone="warning" class="mb-6">
        Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.
    </Notice>

    <Card data-tour="daftar">
        <CardContent>
            <Empty v-if="!periods.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ReceiptTextIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada rincian</EmptyTitle>
                    <EmptyDescription>Rincian tampil setelah periode diserahkan ke Finance.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <ul v-else class="divide-y">
                <li
                    v-for="one in periods"
                    :key="one.period"
                    class="flex flex-wrap items-center justify-between gap-3 py-3"
                >
                    <div>
                        <Link :href="payrollRoutes.payslip(one.period)" class="font-medium underline">
                            {{ spokenMonth(one.period) }}
                        </Link>
                        <p class="text-sm text-muted-foreground">
                            {{ formatDate(one.from) }} – {{ formatDate(one.to) }}
                        </p>
                    </div>
                    <div class="flex items-center gap-3">
                        <Badge variant="outline">{{ one.payslip ? 'Slip gaji' : 'Rincian upah' }}</Badge>
                        <Badge variant="outline">{{ stateLabels[one.state] }}</Badge>
                        <span class="font-medium tabular-nums">{{ rupiah(one.net) }}</span>
                    </div>
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
