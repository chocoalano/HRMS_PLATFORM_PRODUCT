<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { GitBranchIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDateTime } from '@/shared/lib/format';
import { analyticsRoutes } from '../../api/routes';
import LoadingRows from '../../components/LoadingRows.vue';
import TrailTable from '../../components/TrailTable.vue';
import { hopSourceLabels } from '../../schemas/labels';
import type { TrailChain } from '../../types';

const props = defineProps<{
    tenant: string;
    correlation_id: string;
    /** Not there until the server has read it. */
    chain?: TrailChain;
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('audit.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const empty = computed(
    () => props.chain !== undefined && props.chain.audit.length === 0 && props.chain.hops.length === 0,
);

const guide = computed(() => ({
    id: 'rantai-audit',
    tour: [
        {
            target: 'rantai',
            title: 'Satu rantai',
            text: 'Semua yang tercatat atas satu permintaan: baris jejak audit, event yang terbit, dan pengirimannya.',
        },
    ],
    steps: [
        'Baris jejak ditampilkan dari yang tertua, supaya urutan kejadian terbaca dari atas ke bawah.',
        'Event dan pengiriman hanya menampilkan nama, objek, waktu, status, dan jumlah percobaan; isi pesan tidak ditampilkan.',
        'Kembali ke jejak audit untuk menyaring dengan cara lain.',
    ],
}));
</script>

<template>
    <PageHeader
        title="Rantai kejadian"
        :description="`Semua yang tercatat untuk ID korelasi ${correlation_id}.`"
        :back="{ href: analyticsRoutes.trail, label: 'Jejak audit' }"
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin membaca jejak audit di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6" data-tour="rantai">
        <Notice v-if="problems.chain" tone="danger">{{ problems.chain }}</Notice>
        <LoadingRows v-if="chain === undefined" label="Memuat rantai kejadian" />
        <Empty v-else-if="empty">
            <EmptyHeader>
                <EmptyMedia variant="icon"><GitBranchIcon /></EmptyMedia>
                <EmptyTitle>Tidak ada jejak untuk ID korelasi ini</EmptyTitle>
                <EmptyDescription
                    >Periksa kembali ID-nya; ID korelasi dibuat satu untuk tiap permintaan.</EmptyDescription
                >
            </EmptyHeader>
        </Empty>
        <template v-else>
            <Card>
                <CardHeader>
                    <CardTitle class="text-base">Baris jejak audit</CardTitle>
                    <CardDescription>Yang tertua di atas.</CardDescription>
                </CardHeader>
                <CardContent class="overflow-x-auto">
                    <p v-if="chain.audit.length === 0" class="text-sm text-muted-foreground">
                        Tidak ada baris jejak audit untuk ID ini.
                    </p>
                    <TrailTable v-else :entries="chain.audit" :can="{ manage: false }" />
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle class="text-base">Event dan pengiriman</CardTitle>
                    <CardDescription>Tanpa isi pesan dan tanpa teks galat penerima.</CardDescription>
                </CardHeader>
                <CardContent class="overflow-x-auto">
                    <p v-if="chain.hops.length === 0" class="text-sm text-muted-foreground">
                        Tidak ada event atau pengiriman untuk ID ini.
                    </p>
                    <Table v-else>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Waktu</TableHead>
                                <TableHead>Jenis</TableHead>
                                <TableHead>Nama</TableHead>
                                <TableHead>Objek</TableHead>
                                <TableHead>Status</TableHead>
                                <TableHead>Percobaan</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="(hop, at) in chain.hops" :key="at">
                                <TableCell class="whitespace-nowrap">{{ formatDateTime(hop.at) }}</TableCell>
                                <TableCell>{{ hopSourceLabels[hop.source] }}</TableCell>
                                <TableCell class="font-mono text-xs">{{ hop.name }}</TableCell>
                                <TableCell>{{ hop.subject.text }}</TableCell>
                                <TableCell><Badge variant="outline">{{ hop.state }}</Badge></TableCell>
                                <TableCell>{{ hop.attempts }}</TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </CardContent>
            </Card>
        </template>
    </div>
</template>
