<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { ScaleIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDate, formatDateTime } from '@/shared/lib/format';
import { integrationsRoutes } from '../../api/routes';
import LoadingRows from '../../components/LoadingRows.vue';
import ReconciliationResult from '../../components/ReconciliationResult.vue';
import ReconciliationUpload from '../../components/ReconciliationUpload.vue';
import type { ReconciliationDetail, ReconciliationLimits, ReconciliationRun, SubscriptionChoice } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

defineProps<{
    tenant: string;
    today: string;
    subscriptions: SubscriptionChoice[];
    limits: ReconciliationLimits;
    /** Where the reconciliation of the accounting hand-over of payroll is: it is linked, not copied. */
    payroll_path: string;
    /** The run whose result is open. */
    selected: ReconciliationDetail | null;
    /** Not there until the server has read it. */
    runs?: ReconciliationRun[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('integrations.manage'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);

const guide = {
    id: 'integrations-reconciliation',
    tour: [
        {
            target: 'unggah',
            title: 'Periksa',
            text: 'Pilih hari, lalu periksa internal, atau unggah daftar ID event yang dimiliki penerima.',
        },
        {
            target: 'hasil',
            title: 'Hasil',
            text: `Tiga kelompok: kurang di penerima, tak dikenal di ${appName.value}, dan cocok di kedua pihak.`,
        },
        {
            target: 'riwayat',
            title: 'Riwayat',
            text: 'Pemeriksaan yang pernah dijalankan; buka satu untuk melihat hasilnya lagi.',
        },
    ],
    steps: [
        'Minta penerima mengekspor ID event yang sudah diterimanya pada rentang hari yang sama, sebagai berkas satu kolom.',
        'Pilih langganan dan hari, unggah daftarnya, lalu periksa. Berkas hanya dibaca dan dibandingkan, tidak disimpan.',
        `Kurang di penerima dapat dikirim ulang sekali; ID yang tak dikenal di ${appName.value} hanya dilaporkan dan tidak diubah.`,
        'Pemeriksaan internal membuat pengiriman yang seharusnya ada tetapi tidak pernah dibuat; aman diulang.',
    ],
};

const kindLabels = { internal: 'Internal', list: 'Dengan daftar' } as const;
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Rekonsiliasi event"
        :description="`Cocokkan event yang ${appName} kirim dengan yang diterima penerima, berdasarkan ID event.`"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin mengelola integrasi di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.reconciliation" tone="danger">{{ problems.reconciliation }}</Notice>
        <Notice v-if="problems.file" tone="danger" title="Daftar tidak dapat dibaca">{{ problems.file }}</Notice>
        <Notice v-if="problems.from || problems.to" tone="danger">{{ problems.from ?? problems.to }}</Notice>

        <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
            <Card>
                <CardHeader>
                    <h2 class="text-base font-medium">Jalankan pemeriksaan</h2>
                    <CardDescription>
                        Dibatasi oleh langganan aktif; satu pemeriksaan membaca paling banyak
                        {{ limits.max_ids.toLocaleString('id-ID') }} event.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <ReconciliationUpload
                        :tenant="tenant"
                        :today="today"
                        :limits="limits"
                        :subscriptions="subscriptions"
                    />
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <h2 class="text-base font-medium">Rekonsiliasi akuntansi payroll</h2>
                    <CardDescription>
                        Serah-terima periode ke sistem akuntansi direkonsiliasi di halaman payroll, bukan di sini.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <Link :href="payroll_path" class="text-sm underline">Buka rekonsiliasi akuntansi payroll</Link>
                </CardContent>
            </Card>
        </div>

        <ReconciliationResult v-if="selected" :tenant="tenant" :run="selected" />

        <Card data-tour="riwayat">
            <CardHeader>
                <h2 class="text-base font-medium">Riwayat pemeriksaan</h2>
                <CardDescription>Yang terbaru di atas.</CardDescription>
            </CardHeader>
            <CardContent>
                <LoadingRows v-if="runs === undefined" label="Memuat riwayat" />
                <Empty v-else-if="runs.length === 0">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><ScaleIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada rekonsiliasi</EmptyTitle>
                        <EmptyDescription>
                            Hasil tiap pemeriksaan tersimpan di sini, dengan hitungan dan ID event yang bermasalah.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Dijalankan</TableHead>
                            <TableHead>Jenis</TableHead>
                            <TableHead>Jendela</TableHead>
                            <TableHead class="text-right">Kurang</TableHead>
                            <TableHead class="text-right">Tak dikenal</TableHead>
                            <TableHead><span class="sr-only">Buka</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="run in runs" :key="run.id">
                            <TableCell>{{ formatDateTime(run.created_at) }}</TableCell>
                            <TableCell>
                                <Badge variant="outline">{{ kindLabels[run.kind] }}</Badge>
                                <span v-if="run.subscription" class="block text-xs text-muted-foreground">{{
                                    run.subscription
                                }}</span>
                            </TableCell>
                            <TableCell class="text-sm">
                                {{ formatDate(run.window_from.slice(0, 10)) }} sampai
                                {{ formatDate(run.window_to.slice(0, 10)) }}
                            </TableCell>
                            <TableCell class="text-right tabular-nums">{{
                                run.kind === 'list' ? run.missing : run.orphans
                            }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{
                                run.kind === 'list' ? run.unknown : '-'
                            }}</TableCell>
                            <TableCell class="text-right">
                                <Link :href="integrationsRoutes.reconciliationRun(run.id)" class="text-sm underline"
                                    >Lihat hasil</Link
                                >
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>
</template>
