<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { ListChecksIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDateTime } from '@/shared/lib/format';
import { analyticsRoutes } from '../../api/routes';
import CertifyDialog from '../../components/CertifyDialog.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import OwnerDialog from '../../components/OwnerDialog.vue';
import { standingText } from '../../schemas/dashboard';
import { datasetLabels, metricClassHints, metricClassLabels, ownerRoleLabels } from '../../schemas/labels';
import type { CatalogCan, CatalogRow, OwnerChoice } from '../../types';

const props = defineProps<{
    tenant: string;
    can: CatalogCan;
    /** Who may be named the owner; only the manager of analytics is given the list. */
    owners: OwnerChoice[];
    /** Not there until the server has read them. */
    metrics?: CatalogRow[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('analytics.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const problem = computed(() => problems.value.owner ?? problems.value.validation_note ?? problems.value.metric);
const certifying = ref<CatalogRow | null>(null);
const naming = ref<CatalogRow | null>(null);
const certifyOpen = computed({
    get: () => certifying.value !== null,
    set: (open) => {
        if (!open) certifying.value = null;
    },
});
const namingOpen = computed({
    get: () => naming.value !== null,
    set: (open) => {
        if (!open) naming.value = null;
    },
});

const variants = { official: 'default', unofficial: 'outline', hidden: 'secondary' } as const;

const guide = computed(() => ({
    id: 'katalog-metrik',
    tour: [
        {
            target: 'daftar',
            title: 'Daftar metrik',
            text: 'Semua metrik yang dikenal aplikasi, dengan versi rumusnya. Rumus ditulis di kode dan ditinjau seperti kode; yang Anda putuskan di sini hanya sertifikasinya.',
        },
        {
            target: 'status',
            title: 'Status sertifikasi',
            text: 'Metrik operasional tampil di dasbor dengan label bila belum tersertifikasi. Metrik payroll dan legal tidak tampil sebagai angka sebelum disertifikasi.',
        },
        ...(props.can.manage
            ? [
                  {
                      target: 'aksi',
                      title: 'Pemilik dan sertifikasi',
                      text: 'Tetapkan pemilik lebih dulu, lalu sertifikasi. Pemilik dan yang mensertifikasi harus orang berbeda.',
                  },
              ]
            : []),
    ],
    steps: [
        'Baca status tiap metrik; arahkan ke nama metrik untuk membuka perinciannya.',
        ...(props.can.manage
            ? [
                  'Pilih Pemilik untuk menetapkan siapa yang menjawab bila angkanya dipertanyakan.',
                  'Pilih Sertifikasi setelah angkanya dicocokkan dengan angka yang sudah Anda pegang. Untuk payroll dan legal, tulis dengan apa dicocokkan.',
                  'Menaikkan versi rumus di kode membuat sertifikasi harus diulang.',
              ]
            : ['Halaman ini hanya dibaca. Menetapkan pemilik dan mensertifikasi memerlukan izin mengelola analytics.']),
    ],
}));
</script>

<template>
    <PageHeader
        title="Katalog metrik"
        description="Metrik yang menjadi angka dasbor dan laporan, beserta status sertifikasi dan pemiliknya."
        :back="{ href: analyticsRoutes.dashboard, label: 'Ringkasan' }"
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin melihat katalog metrik di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problem" tone="danger">{{ problem }}</Notice>

        <Card data-tour="daftar">
            <CardHeader>
                <CardTitle class="text-base">Metrik</CardTitle>
                <CardDescription>
                    Angka dasbor dan laporan memakai rumus yang sama. Yang belum tersertifikasi diberi label, dan yang
                    menyangkut uang atau hukum disembunyikan sampai disertifikasi.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <LoadingRows v-if="metrics === undefined" label="Memuat katalog metrik" :rows="6" />
                <Empty v-else-if="metrics.length === 0">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><ListChecksIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada metrik</EmptyTitle>
                        <EmptyDescription
                            >Katalog metrik dimuat dari kode aplikasi; bila kosong, hubungi admin.</EmptyDescription
                        >
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead scope="col">Metrik</TableHead>
                            <TableHead scope="col">Kelas</TableHead>
                            <TableHead scope="col">Status</TableHead>
                            <TableHead scope="col">Pemilik</TableHead>
                            <TableHead v-if="can.manage" scope="col">Aksi</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="row in metrics" :key="row.key" :data-metric="row.key">
                            <TableCell class="min-w-56 whitespace-normal">
                                <Link
                                    v-if="row.standing !== 'hidden'"
                                    :href="analyticsRoutes.metric(row.key)"
                                    class="font-medium underline-offset-4 hover:underline"
                                >
                                    {{ row.name }}
                                </Link>
                                <span v-else class="font-medium">{{ row.name }}</span>
                                <span class="block text-xs text-muted-foreground">
                                    Versi {{ row.version }} · {{ datasetLabels[row.dataset] ?? row.dataset }}
                                </span>
                                <span class="block max-w-prose text-xs text-muted-foreground">{{ row.formula }}</span>
                            </TableCell>
                            <TableCell>
                                <Badge variant="secondary" :title="metricClassHints[row.class]">
                                    {{ metricClassLabels[row.class] }}
                                </Badge>
                            </TableCell>
                            <TableCell class="min-w-44 whitespace-normal" data-tour="status">
                                <Badge :variant="variants[row.standing]">{{ standingText(row) }}</Badge>
                                <span v-if="row.certified_by" class="block text-xs text-muted-foreground">
                                    Oleh {{ row.certified_by }}
                                    <template v-if="row.certified_at">
                                        · {{ formatDateTime(row.certified_at) }}</template
                                    >
                                </span>
                                <span v-if="row.note" class="block text-xs text-muted-foreground">
                                    Dicocokkan dengan: {{ row.note }}
                                </span>
                            </TableCell>
                            <TableCell class="whitespace-normal">
                                <span v-if="row.owner">{{ row.owner }}</span>
                                <span v-else class="text-muted-foreground">
                                    Belum ada ({{ ownerRoleLabels[row.owner_role] ?? row.owner_role }})
                                </span>
                            </TableCell>
                            <TableCell v-if="can.manage" class="whitespace-normal">
                                <div class="flex flex-wrap gap-2" data-tour="aksi">
                                    <Button type="button" size="sm" variant="outline" @click="naming = row">
                                        Pemilik
                                    </Button>
                                    <Button
                                        type="button"
                                        size="sm"
                                        :disabled="row.state === 'certified' || row.state === 'retired'"
                                        @click="certifying = row"
                                    >
                                        Sertifikasi
                                    </Button>
                                </div>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>

    <CertifyDialog
        v-if="certifying"
        :key="`certify-${certifying.key}-${certifying.version}`"
        v-model:open="certifyOpen"
        :tenant="tenant"
        :metric="certifying"
        :errors="problems"
    />
    <OwnerDialog
        v-if="naming"
        :key="`owner-${naming.key}`"
        v-model:open="namingOpen"
        :tenant="tenant"
        :metric="naming"
        :owners="owners"
        :errors="problems"
    />
</template>
