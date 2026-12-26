<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { ArchiveIcon, LockIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDateTime, formatMonth, formatNumber } from '@/shared/lib/format';
import HoldDialog from '../../components/HoldDialog.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import ReleaseDialog from '../../components/ReleaseDialog.vue';
import RuleRow from '../../components/RuleRow.vue';
import { holdScopeText } from '../../schemas/audit';
import type { AuditCan, DisposableReport, LegalHold, RetentionLimits, RetentionRule } from '../../types';

const props = defineProps<{
    tenant: string;
    can: AuditCan;
    limits: RetentionLimits;
    /** Not there until the server has read them. */
    rules?: RetentionRule[];
    holds?: LegalHold[];
    disposable?: DisposableReport;
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('audit.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);

const placing = ref(false);
const releasing = ref<LegalHold | null>(null);
const releaseOpen = ref(false);

function release(hold: LegalHold) {
    releasing.value = hold;
    releaseOpen.value = true;
}

const guide = computed(() => ({
    id: 'retensi-audit',
    tour: [
        {
            target: 'masa-simpan',
            title: 'Masa simpan',
            text: 'Berapa tahun baris tiap kategori dipertahankan. Tanpa aturan, tidak ada baris yang dihitung layak dilepas.',
        },
        {
            target: 'layak-dilepas',
            title: 'Layak dilepas',
            text: 'Hitungan baris yang sudah lewat masa simpan dan tidak ditahan. Aplikasi hanya menghitung, tidak menghapus.',
        },
        {
            target: 'penahanan',
            title: 'Penahanan hukum',
            text: 'Menahan objek, pelaku, atau periode dari hitungan layak dilepas, misalnya selama ada sengketa.',
        },
    ],
    steps: [
        'Atur masa simpan tiap kategori; batas bawahnya 5 tahun dan batas atasnya 50 tahun.',
        'Baca Layak dilepas untuk tahu berapa baris yang sudah lewat masa simpan, per bulan.',
        'Aplikasi tidak pernah menghapus baris audit; pelepasan fisiknya adalah prosedur DBA yang tertulis.',
        ...(props.can.manage
            ? ['Pasang penahanan sebelum prosedur itu dijalankan bila ada baris yang harus tetap disimpan.']
            : ['Halaman ini hanya dibaca. Mengatur masa simpan dan penahanan memerlukan izin mengelola audit.']),
    ],
}));
</script>

<template>
    <PageHeader
        title="Retensi dan penahanan"
        description="Berapa lama jejak audit disimpan, apa yang sudah layak dilepas, dan apa yang ditahan."
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin membaca pengaturan retensi di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.years" tone="danger">{{ problems.years }}</Notice>
        <Notice v-if="problems.category" tone="danger">{{ problems.category }}</Notice>
        <Notice v-if="problems.hold" tone="danger">{{ problems.hold }}</Notice>
        <Notice v-if="problems.scope" tone="danger">{{ problems.scope }}</Notice>

        <Card data-tour="masa-simpan">
            <CardHeader>
                <CardTitle class="text-base">Masa simpan per kategori</CardTitle>
                <CardDescription>
                    Antara {{ limits.min }} dan {{ limits.max }} tahun. Kategori yang belum diatur tidak pernah dihitung
                    layak dilepas.
                </CardDescription>
            </CardHeader>
            <CardContent class="overflow-x-auto">
                <LoadingRows v-if="rules === undefined" label="Memuat aturan masa simpan" :rows="4" />
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Kategori</TableHead>
                            <TableHead>Masa simpan</TableHead>
                            <TableHead>Diatur oleh</TableHead>
                            <TableHead v-if="can.manage"><span class="sr-only">Ubah masa simpan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <RuleRow
                            v-for="rule in rules"
                            :key="`${rule.category}-${rule.years}`"
                            :tenant="tenant"
                            :rule="rule"
                            :limits="limits"
                            :can="can"
                        />
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card data-tour="layak-dilepas">
            <CardHeader>
                <CardTitle class="text-base">Layak dilepas</CardTitle>
                <CardDescription>
                    Baris yang lebih tua dari masa simpan kategorinya dan tidak ditahan, per bulan.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <Notice tone="info">
                    Aplikasi ini tidak menghapus baris audit. Angka di sini hanya hitungan; pelepasan baris yang
                    sebenarnya adalah prosedur DBA yang tertulis, dijalankan dengan sengaja di luar aplikasi.
                </Notice>
                <LoadingRows v-if="disposable === undefined" label="Menghitung baris yang layak dilepas" />
                <Empty v-else-if="disposable.months.length === 0">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><ArchiveIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada baris yang lewat masa simpan</EmptyTitle>
                        <EmptyDescription>
                            Baris baru dihitung setelah ada aturan masa simpan untuk kategorinya dan umurnya
                            melewatinya.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <template v-else>
                    <p class="text-sm">
                        Jumlah seluruhnya <span class="font-medium">{{ formatNumber(disposable.total) }}</span> baris,
                        per {{ formatDateTime(disposable.as_of) }}.
                    </p>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Bulan</TableHead>
                                <TableHead>Kategori</TableHead>
                                <TableHead class="text-right">Jumlah baris</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="(line, at) in disposable.months" :key="at">
                                <TableCell>{{ formatMonth(line.month) }}</TableCell>
                                <TableCell>{{ line.label }}</TableCell>
                                <TableCell class="text-right">{{ formatNumber(line.count) }}</TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </template>
            </CardContent>
        </Card>

        <Card data-tour="penahanan">
            <CardHeader>
                <div class="flex flex-wrap items-start justify-between gap-2">
                    <div class="flex flex-col gap-1">
                        <CardTitle class="text-base">Penahanan hukum (legal hold)</CardTitle>
                        <CardDescription>
                            Baris yang ditahan tidak dihitung layak dilepas, berapa pun umurnya.
                        </CardDescription>
                    </div>
                    <Button v-if="can.manage" variant="outline" @click="placing = true">
                        <LockIcon aria-hidden="true" />
                        Pasang penahanan
                    </Button>
                </div>
            </CardHeader>
            <CardContent>
                <LoadingRows v-if="holds === undefined" label="Memuat penahanan" />
                <p v-else-if="holds.length === 0" class="text-sm text-muted-foreground">Belum ada penahanan.</p>
                <ul v-else class="flex flex-col gap-3">
                    <li v-for="hold in holds" :key="hold.id" class="flex flex-col gap-1 rounded-md border p-3 text-sm">
                        <span class="flex flex-wrap items-center gap-2">
                            <span class="font-medium">{{ holdScopeText(hold.scope) }}</span>
                            <Badge :variant="hold.released ? 'outline' : 'secondary'">{{
                                hold.released ? 'Dilepas' : 'Berlaku'
                            }}</Badge>
                        </span>
                        <span>{{ hold.reason }}</span>
                        <span class="text-xs text-muted-foreground">
                            Dipasang {{ hold.placed_by }}, {{ formatDateTime(hold.placed_at) }}
                        </span>
                        <span v-if="hold.released" class="text-xs text-muted-foreground">
                            Dilepas {{ hold.released.by }}, {{ formatDateTime(hold.released.at) }}:
                            {{ hold.released.reason }}
                        </span>
                        <div v-else-if="can.manage">
                            <Button size="sm" variant="outline" @click="release(hold)">Lepas penahanan</Button>
                        </div>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>

    <template v-if="can.manage">
        <HoldDialog v-model:open="placing" :tenant="tenant" />
        <ReleaseDialog v-model:open="releaseOpen" :tenant="tenant" :hold="releasing" />
    </template>
</template>
