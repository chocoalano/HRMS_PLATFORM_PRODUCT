<script setup lang="ts">
import { router, usePage } from '@inertiajs/vue3';
import { ScrollTextIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { analyticsRoutes } from '../../api/routes';
import CorrectionDialog from '../../components/CorrectionDialog.vue';
import HoldDialog from '../../components/HoldDialog.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import TrailFiltersForm from '../../components/TrailFilters.vue';
import TrailTable from '../../components/TrailTable.vue';
import { filterAddress } from '../../schemas/audit';
import type { ActionOption, AuditCan, HoldDraft, Option, TrailEntry, TrailFilters, TrailPage } from '../../types';

const props = defineProps<{
    tenant: string;
    can: AuditCan;
    /** The filter in force, as the server read it from the address. */
    filters: TrailFilters;
    categories: Option[];
    actions: ActionOption[];
    /** What is wrong with the filter, when something is. */
    problem?: string | null;
    /** Not there until the server has read it. */
    trail?: TrailPage;
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('audit.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const narrowed = computed(() => Object.keys(filterAddress(props.filters)).length > 0);

const correcting = ref<TrailEntry | null>(null);
const correctionOpen = ref(false);
const holding = ref<Partial<HoldDraft>>({});
const holdOpen = ref(false);

function correct(entry: TrailEntry) {
    correcting.value = entry;
    correctionOpen.value = true;
}

function hold(kind: 'object' | 'actor', entry: TrailEntry) {
    holding.value =
        kind === 'object'
            ? { scope: 'object', object: `${entry.subject?.kind}:${entry.subject?.id}` }
            : { scope: 'actor', actor: entry.actor?.sub ?? '' };
    holdOpen.value = true;
}

function older(cursor: number) {
    router.get(analyticsRoutes.trail, filterAddress(props.filters, cursor), { preserveScroll: true });
}

const guide = computed(() => ({
    id: 'jejak-audit',
    tour: [
        {
            target: 'saring',
            title: 'Saring jejak',
            text: 'Persempit menurut kategori, aksi, pelaku, objek, tanggal, atau ID korelasi.',
        },
        {
            target: 'baris',
            title: 'Baris jejak',
            text: 'Waktu, pelaku, aksi dengan kategorinya, objek, dan rincian yang boleh tampil. Rincian lain disembunyikan.',
        },
        ...(props.can.manage
            ? [
                  {
                      target: 'catatan',
                      title: 'Koreksi dan penahanan',
                      text: 'Baris tidak bisa diubah. Koreksi menambah catatan di sampingnya; penahanan menjaga baris dari pelepasan.',
                  },
              ]
            : []),
    ],
    steps: [
        'Pilih penyaring lalu tekan Terapkan; yang terbaru selalu di atas.',
        'Klik nama pelaku untuk melihat semua barisnya, atau Lihat rantai untuk melihat semua yang terjadi dalam satu permintaan.',
        'Rincian yang tidak diizinkan untuk ditampilkan disembunyikan; sidik hanya sebagian kecil dan tidak memuat nilai.',
        ...(props.can.manage
            ? [
                  'Baris asli tidak pernah diubah. Salah catat? Tulis Koreksi beserta alasannya; catatan itu tampil di samping baris.',
              ]
            : ['Halaman ini hanya dibaca. Menulis koreksi atau penahanan memerlukan izin mengelola audit.']),
    ],
}));
</script>

<template>
    <PageHeader
        title="Jejak audit"
        description="Siapa melakukan apa, kapan, dan atas apa, di organisasi ini."
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin membaca jejak audit di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problem" tone="danger">{{ problem }}</Notice>
        <Notice v-if="problems.correction" tone="danger">{{ problems.correction }}</Notice>
        <Notice tone="info">
            Baris audit tidak pernah diubah atau dihapus. Salah catat diluruskan dengan catatan koreksi di samping
            baris, dan keduanya tampil bersama.
        </Notice>

        <Card>
            <CardHeader>
                <CardTitle class="text-base">Penyaring</CardTitle>
            </CardHeader>
            <CardContent>
                <TrailFiltersForm :filters="filters" :categories="categories" :actions="actions" />
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <CardTitle class="text-base">Baris</CardTitle>
                <CardDescription>Yang terbaru di atas. Rincian dibatasi menurut jenis aksinya.</CardDescription>
            </CardHeader>
            <CardContent data-tour="baris">
                <LoadingRows v-if="trail === undefined" label="Memuat jejak audit" />
                <Empty v-else-if="trail.entries.length === 0">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><ScrollTextIcon /></EmptyMedia>
                        <EmptyTitle>Tidak ada baris</EmptyTitle>
                        <EmptyDescription>
                            <template v-if="narrowed">
                                Tidak ada baris yang cocok dengan penyaring. Longgarkan penyaringnya atau atur ulang.
                            </template>
                            <template v-else>Belum ada yang tercatat di jejak audit.</template>
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <div v-else class="flex flex-col gap-4">
                    <div data-tour="catatan" class="overflow-x-auto">
                        <TrailTable :entries="trail.entries" :can="can" @correct="correct" @hold="hold" />
                    </div>
                    <div v-if="trail.next !== null">
                        <Button variant="outline" @click="older(trail.next)">Muat baris yang lebih lama</Button>
                    </div>
                </div>
            </CardContent>
        </Card>
    </div>

    <template v-if="can.manage">
        <CorrectionDialog v-model:open="correctionOpen" :tenant="tenant" :entry="correcting" />
        <HoldDialog :key="JSON.stringify(holding)" v-model:open="holdOpen" :tenant="tenant" :initial="holding" />
    </template>
</template>
