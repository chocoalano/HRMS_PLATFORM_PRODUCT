<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { FilePlus2Icon, FileSearchIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/shared/components/ui/sheet';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { analyticsRoutes } from '../../api/routes';
import ClassificationBadge from '../../components/ClassificationBadge.vue';
import ExportQueue from '../../components/ExportQueue.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import ReportBuilder from '../../components/ReportBuilder.vue';
import { useReportForm } from '../../composables/useReports';
import { datasetLabel } from '../../schemas/labels';
import { blankSpec } from '../../schemas/report';
import type { Awaiting, Can, Dataset, Reach, Report } from '../../types';

const props = defineProps<{
    tenant: string;
    can: Can;
    datasets: Dataset[];
    reach: Reach;
    /** Not there until the server has read them. */
    reports?: Report[];
    awaiting?: Awaiting[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('analytics.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const composing = computed(() => props.datasets.length > 0);
const creating = ref(false);
const { form, save } = useReportForm(props.tenant);

const guide = computed(() => ({
    id: 'laporan-khusus',
    tour: [
        ...(composing.value
            ? [
                  {
                      target: 'baru',
                      title: 'Laporan baru',
                      text: 'Susun laporan dari bidang yang ditawarkan, tiap bidang diberi kelas kerahasiaannya.',
                  },
              ]
            : []),
        {
            target: 'daftar',
            title: 'Daftar laporan',
            text: 'Laporan milik Anda dan yang dibagikan kepada Anda. Buka satu untuk menjalankannya.',
        },
        ...(props.can.approve
            ? [
                  {
                      target: 'persetujuan',
                      title: 'Menunggu Anda',
                      text: 'Permintaan ekspor orang lain yang butuh persetujuan Anda.',
                  },
              ]
            : []),
    ],
    steps: [
        ...(composing.value
            ? ['Tekan Laporan baru, pilih sumber data dan bidangnya, lalu simpan. Laporan baru bersifat pribadi.']
            : ['Tampilan Anda belum mencakup dataset apa pun, jadi belum ada laporan yang bisa disusun.']),
        'Buka laporan dari daftar untuk pratinjau, menjalankannya, atau melihat riwayat run.',
        ...(props.can.approve
            ? [
                  'Permintaan ekspor yang menunggu Anda tampil di bawah daftar; Anda tidak bisa menyetujui permintaan sendiri.',
              ]
            : []),
    ],
}));

const sharedWord = { private: 'Pribadi', shared: 'Dibagikan' } as const;
</script>

<template>
    <PageHeader
        title="Laporan khusus"
        description="Susun laporan dari bidang yang diizinkan, jalankan, dan ekspor dengan pengawasan."
        :guide="guide"
    >
        <template v-if="allowed && composing" #actions>
            <Button data-tour="baru" @click="creating = true">
                <FilePlus2Icon aria-hidden="true" />
                Laporan baru
            </Button>
        </template>
    </PageHeader>

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin melihat laporan khusus di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.report" tone="danger">{{ problems.report }}</Notice>
        <Notice v-if="problems.export" tone="danger">{{ problems.export }}</Notice>
        <Notice v-if="!composing" tone="info">
            Tampilan Anda belum mencakup dataset apa pun, jadi belum ada yang bisa dipakai menyusun laporan.
        </Notice>

        <Card data-tour="daftar">
            <CardHeader>
                <h2 class="text-base font-medium">Laporan</h2>
                <CardDescription>Milik Anda, dan yang dibagikan kepada Anda. Yang terbaru di atas.</CardDescription>
            </CardHeader>
            <CardContent>
                <LoadingRows v-if="reports === undefined" label="Memuat daftar laporan" />
                <Empty v-else-if="reports.length === 0">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><FileSearchIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada laporan</EmptyTitle>
                        <EmptyDescription v-if="composing">
                            Buat laporan pertama dengan tombol di kanan atas halaman.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Nama</TableHead>
                            <TableHead>Sumber data</TableHead>
                            <TableHead>Kelas</TableHead>
                            <TableHead>Dibagikan</TableHead>
                            <TableHead class="text-right">Versi</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in reports" :key="one.id">
                            <TableCell>
                                <Link
                                    :href="analyticsRoutes.report(one.id)"
                                    class="font-medium underline-offset-4 hover:underline"
                                >
                                    {{ one.name }}
                                </Link>
                                <span v-if="!one.mine" class="block text-xs text-muted-foreground"
                                    >Milik orang lain</span
                                >
                            </TableCell>
                            <TableCell>{{ datasetLabel(one.spec.dataset) }}</TableCell>
                            <TableCell><ClassificationBadge v-if="one.class" :value="one.class" /></TableCell>
                            <TableCell>
                                <Badge :variant="one.visibility === 'shared' ? 'default' : 'secondary'">
                                    {{ sharedWord[one.visibility] }}
                                </Badge>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">{{ one.version }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <ExportQueue v-if="can.approve" data-tour="persetujuan" kind="waiting" :tenant="tenant" :items="awaiting" />
    </div>

    <Sheet v-model:open="creating">
        <SheetContent class="w-full overflow-y-auto sm:max-w-2xl">
            <SheetHeader>
                <SheetTitle>Laporan baru</SheetTitle>
                <SheetDescription>
                    Hanya bidang yang diizinkan yang ditawarkan. Laporan baru bersifat pribadi sampai Anda
                    membagikannya.
                </SheetDescription>
            </SheetHeader>
            <div class="px-4 pb-6">
                <ReportBuilder
                    :datasets="datasets"
                    :reach="reach"
                    :initial="{ name: '', spec: blankSpec(datasets[0]?.key ?? '') }"
                    :errors="form.errors as Record<string, string | undefined>"
                    :processing="form.processing"
                    @submit="(payload) => save(payload, () => (creating = false))"
                />
            </div>
        </SheetContent>
    </Sheet>
</template>
