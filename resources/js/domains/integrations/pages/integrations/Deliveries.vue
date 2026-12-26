<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { CheckIcon, ClockIcon, InboxIcon, RotateCwIcon, TriangleAlertIcon } from '@lucide/vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDateTime } from '@/shared/lib/format';
import { integrationsRoutes } from '../../api/routes';
import { useResend } from '../../composables/useAccounting';
import { deliveryLabels, deliveryTones } from '../../schemas/labels';
import type { Delivery } from '../../types';

const props = defineProps<{
    tenant: string;
    configured: boolean;
    active: boolean;
    pending: number;
    failed: number;
    accepted: number;
    deliveries: Delivery[];
}>();

const { form, resending, resend } = useResend(props.tenant);
const refused = () => (form.errors as Record<string, string | undefined>).delivery;

const guide = {
    id: 'integrations-deliveries',
    tour: [
        {
            target: 'ringkasan',
            title: 'Ringkasan',
            text: 'Berapa kiriman yang menunggu, diterima penerima, dan gagal.',
        },
        {
            target: 'antrean',
            title: 'Antrean',
            text: 'Tiap kiriman dengan jumlah percobaan dan alasan gagal terakhir, tanpa isi jawaban penerima.',
        },
    ],
    steps: [
        'Diterima penerima belum berarti diakui Finance; pengakuan dilakukan di halaman periode.',
        'Kiriman gagal setelah enam kali percobaan (selang 1, 5, 30, 120, dan 720 menit).',
        'Kirim ulang setelah penerima pulih. Isi dan kunci kirimannya tidak berubah, jadi penerima tidak mencatat dua kali.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Antrean kiriman akuntansi"
        description="Serah-terima periode payroll yang dikirim ke sistem akuntansi, dan yang gagal sampai."
    />

    <Notice v-if="refused()" tone="danger" class="mb-6">{{ refused() }}</Notice>
    <Notice tone="info" class="mb-6">
        Semua yang gagal, dari akuntansi dan empat sumber lain, juga terkumpul di
        <Link :href="integrationsRoutes.deadLetters" class="underline">Antrean gagal</Link>
        untuk dikirim ulang atau dibuang dengan alasan.
    </Notice>
    <Notice v-if="!configured" tone="info" class="mb-6">
        Belum ada titik akuntansi.
        <Link :href="integrationsRoutes.accounting" class="underline">Atur titik akuntansi</Link>
    </Notice>
    <Notice v-else-if="!active" tone="warning" class="mb-6">
        Titik akuntansi sedang mati: periode yang diserahkan tidak dikirim.
        <Link :href="integrationsRoutes.accounting" class="underline">Buka pengaturan</Link>
    </Notice>

    <div class="flex flex-col gap-6">
        <Stats data-tour="ringkasan">
            <Stat
                label="Menunggu"
                :value="pending"
                hint="Belum dikirim atau menunggu percobaan ulang"
                :icon="ClockIcon"
            />
            <Stat
                label="Diterima penerima"
                :value="accepted"
                hint="Balasan 2xx, belum tentu diakui"
                :icon="CheckIcon"
            />
            <Stat
                label="Gagal"
                :value="failed"
                hint="Menunggu dikirim ulang"
                :icon="TriangleAlertIcon"
                :tone="failed ? 'warning' : 'default'"
            />
        </Stats>

        <Card data-tour="antrean">
            <CardHeader>
                <h2 class="text-base font-medium">Kiriman</h2>
                <CardDescription>Yang terbaru di atas.</CardDescription>
            </CardHeader>
            <CardContent>
                <Empty v-if="!deliveries.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><InboxIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada kiriman</EmptyTitle>
                        <EmptyDescription>
                            Periode yang diserahkan ke Finance saat titik akuntansi aktif tampil di sini.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Periode</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead class="text-right">Percobaan</TableHead>
                            <TableHead>Terakhir</TableHead>
                            <TableHead><span class="sr-only">Tindakan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in deliveries" :key="one.id">
                            <TableCell>
                                <span class="font-medium">{{ one.subject }}</span>
                                <span class="block text-xs break-all text-muted-foreground">{{ one.key }}</span>
                            </TableCell>
                            <TableCell>
                                <Badge :variant="deliveryTones[one.status]">{{ deliveryLabels[one.status] }}</Badge>
                                <span v-if="one.next_attempt_at" class="block text-xs text-muted-foreground">
                                    Dicoba lagi {{ formatDateTime(one.next_attempt_at) }}
                                </span>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ one.attempts }}
                                <span v-if="one.resends" class="block text-xs text-muted-foreground">
                                    Dikirim ulang {{ one.resends }}×
                                </span>
                            </TableCell>
                            <TableCell class="text-sm">
                                <template v-if="one.last_attempt_at">{{
                                    formatDateTime(one.last_attempt_at)
                                }}</template>
                                <span v-if="one.last_error" class="block text-xs text-muted-foreground">
                                    {{ one.last_error }}
                                </span>
                            </TableCell>
                            <TableCell class="text-right">
                                <Button
                                    v-if="one.status === 'failed'"
                                    size="sm"
                                    variant="outline"
                                    @click="resending = one.id"
                                >
                                    <RotateCwIcon aria-hidden="true" />
                                    Kirim ulang
                                </Button>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>

    <ConfirmDialog
        :open="resending !== null"
        title="Kirim ulang ke sistem akuntansi?"
        description="Isi dan kunci idempotensi kiriman ini tidak berubah. Percobaan dihitung dari awal dan hasilnya tampil dalam semenit."
        confirm-label="Kirim ulang"
        :processing="form.processing"
        @update:open="resending = $event ? resending : null"
        @confirm="resend"
    />
</template>
