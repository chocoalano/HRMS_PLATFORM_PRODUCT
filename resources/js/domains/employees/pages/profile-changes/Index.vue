<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { FileCheck2Icon } from '@lucide/vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDateTime } from '@/shared/lib/format';
import { employeeRoutes } from '../../api/routes';
import { profileFieldLabels } from '../../schemas/labels';
import type { WaitingChange } from '../../types';

defineProps<{ tenant: string; pending: WaitingChange[] }>();

const guide = {
    id: 'perubahan-data',
    tour: [
        {
            target: 'antrean',
            title: 'Menunggu keputusan',
            text: 'Perubahan data pribadi yang diajukan karyawan. Yang paling lama menunggu ada di atas.',
        },
    ],
    steps: [
        'Tekan Periksa untuk membandingkan data sekarang dengan yang diajukan.',
        'Buka buktinya, lalu setujui, atau tolak dengan alasan.',
    ],
};
</script>

<template>
    <PageHeader title="Perubahan data" description="Data pribadi yang diajukan karyawan." :guide="guide" />

    <Card data-tour="antrean">
        <CardContent>
            <Empty v-if="!pending.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><FileCheck2Icon aria-hidden="true" /></EmptyMedia>
                    <EmptyTitle>Tidak ada yang menunggu</EmptyTitle>
                    <EmptyDescription>Pengajuan baru muncul di sini dan di notifikasi Anda.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <Table v-else>
                <TableHeader>
                    <TableRow>
                        <TableHead>Karyawan</TableHead>
                        <TableHead>Yang diubah</TableHead>
                        <TableHead>Bukti</TableHead>
                        <TableHead>Diajukan</TableHead>
                        <TableHead><span class="sr-only">Tindakan</span></TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="change in pending" :key="change.id">
                        <TableCell>
                            <p class="font-medium">{{ change.employee }}</p>
                            <p class="text-sm text-muted-foreground">{{ change.employee_number }}</p>
                        </TableCell>
                        <TableCell class="whitespace-normal">
                            {{ change.fields.map((field) => profileFieldLabels[field]).join(', ') }}
                        </TableCell>
                        <TableCell>
                            <Badge variant="secondary">{{ change.has_evidence ? 'Ada' : 'Tanpa bukti' }}</Badge>
                        </TableCell>
                        <TableCell>{{ formatDateTime(change.created_at) }}</TableCell>
                        <TableCell class="text-right">
                            <Button as-child size="sm" variant="outline">
                                <Link :href="employeeRoutes.profileChange(change.id)">Periksa</Link>
                            </Button>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </CardContent>
    </Card>
</template>
