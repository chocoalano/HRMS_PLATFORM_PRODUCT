<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { FileQuestionIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDateTime } from '@/shared/lib/format';
import { integrationsRoutes } from '../../api/routes';
import LoadingRows from '../../components/LoadingRows.vue';
import { contentRows } from '../../schemas/content';
import { sourceLabels } from '../../schemas/labels';
import type { DeadLetterItem } from '../../types';

defineProps<{
    tenant: string;
    source: string;
    id: number;
    /** Not there until the server has read it. */
    item?: DeadLetterItem;
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('integrations.manage'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);

const guide = {
    id: 'integrations-dead-letter',
    tour: [
        {
            target: 'butir',
            title: 'Butir yang gagal',
            text: 'Dari mana asalnya, event apa, ke mana tujuannya, dan alasan gagalnya.',
        },
        {
            target: 'isi',
            title: 'Isi pesan',
            text: 'Hanya kunci yang dijanjikan katalog event. Nilai yang tidak boleh dilihat tampil sebagai Disembunyikan; rahasia dan tanda tangan tidak pernah tampil.',
        },
    ],
    steps: [
        'Baca alasan gagal dan isi pesan untuk memastikan butir ini yang Anda cari.',
        'Isi yang tampil sudah disaring menurut katalog event: kunci di luar katalog tidak ditampilkan sama sekali, dan data orang atau uang hanya tampil sebagai rujukan nomor.',
        'Kirim ulang atau buang dari halaman antrean gagal; halaman ini hanya untuk melihat.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Isi butir gagal"
        description="Isi pesan yang gagal, hanya sebagian yang dijanjikan katalog event."
        :back="{ href: integrationsRoutes.deadLetters, label: 'Antrean gagal' }"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin mengelola integrasi di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.letter" tone="danger">{{ problems.letter }}</Notice>
        <LoadingRows v-if="item === undefined" label="Memuat butir" />
        <template v-else>
            <Card data-tour="butir">
                <CardHeader>
                    <div class="flex flex-wrap items-center gap-2">
                        <h2 class="text-base font-medium break-all">{{ item.event }}</h2>
                        <Badge variant="outline">{{ sourceLabels[item.source] }}</Badge>
                    </div>
                    <CardDescription>
                        <span class="break-all">{{ item.reference }}</span>
                        · {{ item.attempts }} percobaan · gagal {{ formatDateTime(item.failed_at) }}
                        <template v-if="item.target"> · tujuan {{ item.target }}</template>
                    </CardDescription>
                </CardHeader>
                <CardContent class="text-sm">
                    <p v-if="item.error">{{ item.error }}</p>
                    <p v-else class="text-muted-foreground">Alasan tidak tercatat</p>
                </CardContent>
            </Card>

            <Card data-tour="isi">
                <CardHeader>
                    <h2 class="text-base font-medium">Isi pesan</h2>
                    <CardDescription>
                        Kunci yang dijanjikan katalog event. Yang disembunyikan adalah data orang, uang, dan teks bebas.
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <Empty v-if="contentRows(item.content).length === 0">
                        <EmptyHeader>
                            <EmptyMedia variant="icon"><FileQuestionIcon /></EmptyMedia>
                            <EmptyTitle>Tidak ada isi yang boleh ditampilkan</EmptyTitle>
                            <EmptyDescription>
                                Katalog event tidak menjanjikan satu pun kunci dari pesan ini, jadi tidak ada yang
                                ditampilkan.
                            </EmptyDescription>
                        </EmptyHeader>
                    </Empty>
                    <Table v-else>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Kunci</TableHead>
                                <TableHead>Nilai</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="row in contentRows(item.content)" :key="row.key">
                                <TableCell class="font-mono text-xs break-all">{{ row.key }}</TableCell>
                                <TableCell class="break-all">
                                    <Badge v-if="row.hidden" variant="secondary">Disembunyikan</Badge>
                                    <template v-else>{{ row.text }}</template>
                                </TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>
        </template>
    </div>
</template>
