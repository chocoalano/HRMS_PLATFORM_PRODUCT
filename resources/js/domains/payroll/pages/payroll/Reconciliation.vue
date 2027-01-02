<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { computed } from 'vue';
import { DownloadIcon, ScaleIcon, SendIcon, TriangleAlertIcon } from '@lucide/vue';

import { integrationsRoutes } from '@/domains/integrations';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { payrollRoutes } from '../../api/routes';
import { useUnsentDeliveries } from '../../composables/usePayroll';
import { deliveryStateLabels, exceptionLabels, rupiah, spokenMonth, stateLabels } from '../../schemas/labels';
import type { Reconciliation } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

const props = defineProps<{
    tenant: string;
    report: Reconciliation;
    can_deliveries: boolean;
}>();

const unsent = useUnsentDeliveries(props.tenant);
const refusal = computed(() => (unsent.form.errors as Partial<Record<string, string>>).period);
const endpointReason = computed(() =>
    props.report.endpoint === 'missing'
        ? 'Belum ada titik akhir sistem akuntansi. Atur di halaman Titik akuntansi.'
        : props.report.endpoint === 'inactive'
          ? 'Titik akhir sistem akuntansi ada tetapi sedang dimatikan. Aktifkan di halaman Titik akuntansi.'
          : null,
);

const guide = {
    id: 'payroll-reconciliation',
    tour: [
        {
            target: 'ringkasan',
            title: 'Ringkasan',
            text: 'Selisih yang masih terbuka dan kiriman ke sistem akuntansi yang gagal.',
        },
        {
            target: 'selisih',
            title: 'Per periode',
            text: 'Total yang diserahkan, total yang diakui Finance, selisihnya, dan umur masalah yang terbuka.',
        },
        {
            target: 'belum-dikirim',
            title: 'Belum pernah dikirim',
            text: 'Periode yang diserahkan sebelum sistem akuntansi disambungkan tidak dikirim otomatis. Kirim di sini bila memang perlu.',
        },
        {
            target: 'unduh',
            title: 'Unduh',
            text: 'Seluruh tabel sebagai CSV untuk dibawa ke rapat tutup buku.',
        },
    ],
    steps: [
        'Selisih muncul saat total yang diakui Finance berbeda dari total yang diserahkan. Periode tetap berstatus diserahkan sampai ada pengakuan yang cocok.',
        'Diterima penerima hanya berarti sistem akuntansi menerima kirimannya; pengakuan Finance tetap diperlukan.',
        'Buka periodenya untuk menutup selisih dengan catatan.',
        'Periode yang diserahkan sebelum titik akhir sistem akuntansi ada tidak dikirim sendiri, agar data gaji lama tidak terkirim tanpa diminta. Kirim lewat tombol di kartu Belum pernah dikirim; tiap periode hanya terkirim sekali.',
    ],
};

const age = (days: number | null) => (days === null ? '–' : days === 0 ? 'Hari ini' : `${days} hari`);
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Selisih akuntansi"
        description="Total yang diserahkan dibandingkan dengan yang diakui Finance, dan nasib kirimannya ke sistem akuntansi."
    />

    <div class="flex flex-col gap-6">
        <Stats data-tour="ringkasan">
            <Stat
                label="Selisih terbuka"
                :value="report.open_mismatches"
                hint="Pengakuan berbeda dari total"
                :icon="ScaleIcon"
                :tone="report.open_mismatches ? 'warning' : 'default'"
            />
            <Stat
                label="Kiriman gagal"
                :value="report.open_failed_deliveries"
                hint="Belum sampai ke sistem akuntansi"
                :icon="SendIcon"
                :tone="report.open_failed_deliveries ? 'warning' : 'default'"
            />
            <Stat
                label="Jumlah selisih terbuka"
                :value="rupiah(report.open_difference)"
                hint="Jumlah mutlak"
                :icon="TriangleAlertIcon"
            />
        </Stats>

        <Card v-if="report.unsent.length" data-tour="belum-dikirim">
            <CardHeader>
                <div class="flex flex-wrap items-center justify-between gap-3">
                    <h2 class="text-base font-medium">Belum pernah dikirim</h2>
                    <Button
                        type="button"
                        :disabled="unsent.form.processing || report.endpoint !== 'active'"
                        @click="unsent.send"
                    >
                        <SendIcon aria-hidden="true" />
                        Kirim {{ report.unsent.length }} periode
                    </Button>
                </div>
                <CardDescription>
                    Periode yang sudah diserahkan ke Finance dan belum diakui, tetapi tidak pernah dikirim ke sistem
                    akuntansi, misalnya karena titik akhirnya baru disambungkan sesudahnya. {{ appName }} tidak
                    mengirimnya sendiri. Tiap periode terkirim paling banyak sekali.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <Notice v-if="endpointReason" tone="warning" title="Belum bisa dikirim">{{ endpointReason }}</Notice>
                <p v-if="refusal" class="text-sm text-destructive" role="alert">
                    {{ refusal }}
                </p>
                <ul class="flex flex-col gap-1 text-sm">
                    <li v-for="one in report.unsent" :key="one.period" class="flex justify-between gap-3">
                        <span
                            >{{ spokenMonth(one.period) }}
                            <span class="text-muted-foreground">versi {{ one.version }}</span></span
                        >
                        <span class="tabular-nums">{{ rupiah(one.total) }}</span>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card data-tour="selisih">
            <CardHeader>
                <div class="flex flex-wrap items-center justify-between gap-3">
                    <h2 class="text-base font-medium">Periode</h2>
                    <div class="flex flex-wrap gap-2">
                        <Button v-if="can_deliveries" as-child variant="outline">
                            <Link :href="integrationsRoutes.deliveries">
                                <SendIcon aria-hidden="true" />
                                Antrean kiriman
                            </Link>
                        </Button>
                        <Button v-if="report.rows.length" as-child variant="outline" data-tour="unduh">
                            <a :href="payrollRoutes.reconciliationFile" download>
                                <DownloadIcon aria-hidden="true" />
                                Unduh CSV
                            </a>
                        </Button>
                    </div>
                </div>
                <CardDescription>Hanya periode yang sudah diserahkan ke Finance.</CardDescription>
            </CardHeader>
            <CardContent>
                <Empty v-if="!report.rows.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><ScaleIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada periode yang diserahkan</EmptyTitle>
                        <EmptyDescription>
                            Periode yang sudah diserahkan ke Finance tampil di sini dengan pengakuannya.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Periode</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead class="text-right">Diserahkan</TableHead>
                            <TableHead class="text-right">Diakui</TableHead>
                            <TableHead class="text-right">Selisih</TableHead>
                            <TableHead>Kiriman</TableHead>
                            <TableHead>Terbuka</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in report.rows" :key="`${one.period}-${one.version}`">
                            <TableCell>
                                <Link :href="payrollRoutes.cutoff(one.period)" class="underline">
                                    {{ spokenMonth(one.period) }}
                                </Link>
                                <span class="block text-xs text-muted-foreground">Versi {{ one.version }}</span>
                            </TableCell>
                            <TableCell>
                                <Badge variant="outline">{{ stateLabels[one.state] }}</Badge>
                                <span v-if="one.acknowledged_ref" class="block text-xs text-muted-foreground">
                                    Ref. {{ one.acknowledged_ref }}
                                </span>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ one.snapshot_total === null ? '–' : rupiah(one.snapshot_total) }}
                            </TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ one.acknowledged_total === null ? '–' : rupiah(one.acknowledged_total) }}
                            </TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ one.difference === null ? '–' : rupiah(one.difference) }}
                            </TableCell>
                            <TableCell>
                                <Badge
                                    v-if="one.delivery"
                                    :variant="one.delivery.status === 'failed' ? 'destructive' : 'outline'"
                                >
                                    {{ deliveryStateLabels[one.delivery.status] }}
                                </Badge>
                                <span v-else class="text-sm text-muted-foreground">Tidak dikirim</span>
                            </TableCell>
                            <TableCell class="whitespace-normal">
                                <ul v-if="one.open.length" class="flex flex-col gap-1 text-sm">
                                    <li v-for="open in one.open" :key="open.kind">
                                        {{ exceptionLabels[open.kind] }}
                                        <span class="text-muted-foreground">· {{ age(open.days) }}</span>
                                    </li>
                                </ul>
                                <span v-else class="text-sm text-muted-foreground">Tidak ada</span>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>
</template>
