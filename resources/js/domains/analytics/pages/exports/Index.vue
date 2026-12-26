<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { FileClockIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { Tabs, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDateTime, formatNumber } from '@/shared/lib/format';
import ClassificationBadge from '../../components/ClassificationBadge.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import { decisionLabels, kindOfExportLabels } from '../../schemas/labels';
import type { Classification, LogView } from '../../types';

const props = defineProps<{
    tenant: string;
    /** Not there until the server has read it. */
    log?: LogView;
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('audit.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const shown = ref<'all' | 'request' | 'trail' | 'ungated'>('all');

const entries = computed(() => {
    const all = props.log?.entries ?? [];

    return shown.value === 'all'
        ? all
        : shown.value === 'ungated'
          ? all.filter((entry) => entry.ungated)
          : all.filter((entry) => entry.source === shown.value);
});

const isClass = (word: string | null): word is Classification =>
    word === 'internal' || word === 'confidential' || word === 'sensitive';

/** What came of a line: how it was decided, how often the file was taken, and whether it was taken back. */
function outcome(entry: NonNullable<typeof props.log>['entries'][number]): string {
    const parts: string[] = [];
    if (entry.decision) parts.push(decisionLabels[entry.decision] ?? entry.decision);
    if (entry.revoked) parts.push('dicabut');
    if (entry.downloads) parts.push(`diunduh ${entry.downloads} kali`);
    if (entry.rows !== null) parts.push(`${formatNumber(entry.rows)} baris`);

    return parts.join(', ') || '-';
}

const guide = computed(() => ({
    id: 'log-ekspor',
    tour: [
        {
            target: 'saring',
            title: 'Saring',
            text: 'Pisahkan permintaan, berkas yang diunduh, dan yang keluar tanpa gerbang.',
        },
        {
            target: 'catatan',
            title: 'Catatan ekspor',
            text: 'Siapa meminta, siapa menyetujui, untuk apa, dan berapa baris. Isi berkas tidak ditampilkan.',
        },
        ...((props.log?.ungated ?? 0) > 0
            ? [
                  {
                      target: 'peringatan',
                      title: 'Tanpa gerbang',
                      text: 'Ekspor modul dengan data per orang yang belum melalui persetujuan.',
                  },
              ]
            : []),
    ],
    steps: [
        'Satu ekspor yang melalui gerbang tampil dua kali: sebagai permintaan, dan sebagai berkas yang diunduh.',
        'Pilih Belum melalui gerbang untuk melihat ekspor modul yang membawa data per orang tanpa persetujuan.',
        'Catatan ini hanya dibaca; tidak ada yang bisa diubah dari halaman ini.',
    ],
}));
</script>

<template>
    <PageHeader
        title="Log ekspor"
        description="Siapa meminta, menyetujui, dan mengambil berkas yang memuat data orang."
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin membaca log ekspor di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.log" tone="danger">{{ problems.log }}</Notice>
        <Notice v-if="log && log.ungated > 0" tone="warning" data-tour="peringatan">
            {{ log.ungated }} berkas keluar tanpa gerbang persetujuan. Ekspor ini membawa data per orang yang sensitif;
            jadwalkan agar melewati gerbang.
        </Notice>

        <Card>
            <CardHeader>
                <div data-tour="saring">
                    <Tabs v-model="shown">
                        <TabsList>
                            <TabsTrigger value="all">Semua</TabsTrigger>
                            <TabsTrigger value="request">Permintaan</TabsTrigger>
                            <TabsTrigger value="trail">Pengambilan berkas</TabsTrigger>
                            <TabsTrigger value="ungated">Belum melalui gerbang</TabsTrigger>
                        </TabsList>
                    </Tabs>
                </div>
                <CardDescription>Yang terbaru di atas, paling banyak 100 baris.</CardDescription>
            </CardHeader>
            <CardContent data-tour="catatan">
                <LoadingRows v-if="log === undefined" label="Memuat log ekspor" />
                <Empty v-else-if="entries.length === 0">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><FileClockIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada ekspor</EmptyTitle>
                        <EmptyDescription>Permintaan dan pengambilan berkas tercatat di sini.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Waktu</TableHead>
                            <TableHead>Peristiwa</TableHead>
                            <TableHead>Oleh</TableHead>
                            <TableHead>Tujuan</TableHead>
                            <TableHead>Kelas</TableHead>
                            <TableHead>Hasil</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="(entry, at) in entries" :key="at">
                            <TableCell class="whitespace-nowrap">{{ formatDateTime(entry.at) }}</TableCell>
                            <TableCell>
                                {{ entry.label }}
                                <span class="block text-xs text-muted-foreground">{{
                                    kindOfExportLabels[entry.kind]
                                }}</span>
                                <Badge v-if="entry.ungated" variant="destructive" class="mt-1"
                                    >Belum melalui gerbang</Badge
                                >
                            </TableCell>
                            <TableCell>
                                {{ entry.by ?? 'Akun yang sudah dihapus' }}
                                <span v-if="entry.decided_by" class="block text-xs text-muted-foreground">
                                    Disetujui oleh {{ entry.decided_by }}
                                </span>
                            </TableCell>
                            <TableCell class="max-w-64">{{ entry.purpose ?? '-' }}</TableCell>
                            <TableCell>
                                <ClassificationBadge v-if="isClass(entry.class)" :value="entry.class" />
                                <span v-else>-</span>
                            </TableCell>
                            <TableCell>{{ outcome(entry) }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>
</template>
