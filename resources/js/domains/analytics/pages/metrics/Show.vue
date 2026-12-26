<script setup lang="ts">
import { ChartNoAxesColumnIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { analyticsRoutes } from '../../api/routes';
import BarChart from '../../components/BarChart.vue';
import CertificationBadge from '../../components/CertificationBadge.vue';
import FreshnessStamp from '../../components/FreshnessStamp.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import TrendChart from '../../components/TrendChart.vue';
import { barsOf, changeText, groupBars, measureText, unitOf } from '../../schemas/dashboard';
import { datasetLabels, metricClassHints, metricClassLabels, ownerRoleLabels } from '../../schemas/labels';
import type { Detail, MetricDefinition } from '../../types';

const props = defineProps<{
    tenant: string;
    metric: MetricDefinition;
    /** Not there until the server has read it. */
    detail?: Detail;
}>();

const workspace = useWorkspace();
const allowed = computed(() => workspace.can('analytics.view'));
const card = computed(() => props.detail?.card);
const figure = computed(() => card.value?.figure ?? null);
const unit = computed(() => (figure.value ? unitOf(figure.value.value) : null));
const bars = computed(() => (figure.value?.value.kind === 'bars' ? barsOf(figure.value.value.bars) : []));
const nothing = computed(() => figure.value?.value.kind === 'empty');
const failed = computed(() => props.detail !== undefined && (card.value?.state === 'failed' || figure.value === null));
const privacy =
    'Kelompok yang berisi orang kurang dari ambang privasi organisasi tidak diberi angka, supaya tidak menunjuk seseorang.';

const guide = computed(() => ({
    id: 'perincian-metrik',
    tour: [
        {
            target: 'angka',
            title: 'Angka saat ini',
            text: 'Angka bulan berjalan, pembandingnya (hari yang sama bulan lalu, atau bulan lalu penuh bagi angka kehadiran), versi sertifikasi, kapan dibaca, dan dari mana.',
        },
        {
            target: 'tren',
            title: 'Tren dua belas bulan',
            text: 'Satu titik tiap bulan. Tombol Tampilkan sebagai tabel menampilkan angka yang sama sebagai tabel.',
        },
        {
            target: 'cabang',
            title: 'Per cabang dan departemen',
            text: 'Kelompok dengan orang di bawah ambang privasi hanya ditulis "<5", tanpa angka.',
        },
        { target: 'rumus', title: 'Rumus', text: 'Cara angka ini dihitung, persis seperti yang dipakai laporan.' },
    ],
    steps: [
        'Baca angka dan status sertifikasinya; label "Belum tersertifikasi" berarti klien belum menyetujui rumusnya.',
        'Lihat trennya untuk tahu apakah angka ini biasa atau tidak.',
        'Buka tabel per cabang dan departemen untuk tahu dari mana angkanya datang.',
        'Bandingkan dengan laporan khusus: dataset dan rumusnya sama, jadi angkanya harus sama.',
    ],
}));
</script>

<template>
    <PageHeader
        :title="metric.name"
        :description="`${metricClassLabels[metric.class]} · versi ${metric.version} · ${datasetLabels[metric.dataset] ?? metric.dataset}`"
        :back="{ href: analyticsRoutes.dashboard, label: 'Ringkasan' }"
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin melihat angka analitik di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <LoadingRows v-if="detail === undefined" label="Memuat angka" :rows="4" />
        <Notice v-else-if="failed" tone="danger" title="Angka ini gagal dimuat">
            Angka metrik ini belum bisa dihitung. Muat ulang halaman; bila tetap gagal, hubungi admin.
        </Notice>
        <template v-else-if="card && figure">
            <Card data-tour="angka">
                <CardHeader class="flex flex-row flex-wrap items-start justify-between gap-2">
                    <CardTitle class="text-base">Bulan berjalan</CardTitle>
                    <CertificationBadge :certified="card.certified" :version="card.version" />
                </CardHeader>
                <CardContent class="flex flex-col gap-3">
                    <p class="text-4xl font-semibold tracking-tight tabular-nums" data-slot="metric-value">
                        {{ measureText(figure.value) }}
                    </p>
                    <p v-if="figure.change && unit && figure.earlier" class="text-sm" data-slot="change">
                        {{ changeText(figure.change, unit, figure.earlier) }}
                    </p>
                    <Notice v-if="!card.certified" tone="warning">
                        Metrik ini belum tersertifikasi. Angkanya tampil apa adanya dengan label ini sampai pemegang
                        izin mengelola analytics mensertifikasinya.
                    </Notice>
                    <FreshnessStamp :as-of="figure.as_of" :source="figure.source" :period="figure.period" />
                </CardContent>
            </Card>

            <Empty v-if="nothing">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ChartNoAxesColumnIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada data</EmptyTitle>
                    <EmptyDescription>
                        Belum ada yang bisa dihitung untuk periode ini, misalnya belum ada periode payroll yang dikunci.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>

            <Card v-if="unit" data-tour="tren">
                <CardHeader>
                    <CardTitle class="text-base">Tren dua belas bulan</CardTitle>
                    <CardDescription>Bulan terakhir dihitung sampai hari ini.</CardDescription>
                </CardHeader>
                <CardContent>
                    <TrendChart :points="figure.trend" :unit="unit" :title="`Tren ${metric.name}`" />
                </CardContent>
            </Card>

            <Card v-for="chart in bars" :key="chart.group">
                <CardHeader>
                    <CardTitle class="text-base">{{ chart.title }}</CardTitle>
                    <CardDescription>{{ privacy }}</CardDescription>
                </CardHeader>
                <CardContent>
                    <BarChart :bars="chart.bars" :title="`${metric.name}: ${chart.title}`" :column="chart.title" />
                </CardContent>
            </Card>

            <div data-tour="cabang" class="grid gap-6 lg:grid-cols-2">
                <Card>
                    <CardHeader>
                        <CardTitle class="text-base">Per cabang</CardTitle>
                        <CardDescription>{{ privacy }}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <BarChart
                            v-if="detail.branches && detail.branches.length"
                            :bars="groupBars(detail.branches)"
                            :title="`${metric.name} per cabang`"
                            column="Angka"
                        />
                        <p v-else class="text-sm text-muted-foreground">
                            {{
                                detail.branches === null
                                    ? 'Metrik ini tidak bisa dipecah per cabang.'
                                    : 'Tidak ada cabang dalam tampilan Anda.'
                            }}
                        </p>
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader>
                        <CardTitle class="text-base">Per departemen</CardTitle>
                        <CardDescription>{{ privacy }}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <BarChart
                            v-if="detail.departments && detail.departments.length"
                            :bars="groupBars(detail.departments)"
                            :title="`${metric.name} per departemen`"
                            column="Angka"
                        />
                        <p v-else class="text-sm text-muted-foreground">
                            {{
                                detail.departments === null
                                    ? 'Metrik ini tidak bisa dipecah per departemen.'
                                    : 'Tidak ada departemen dalam tampilan Anda.'
                            }}
                        </p>
                    </CardContent>
                </Card>
            </div>
        </template>

        <Card data-tour="rumus">
            <CardHeader>
                <CardTitle class="text-base">Rumus</CardTitle>
                <CardDescription>Sama dengan yang dipakai laporan khusus pada dataset yang sama.</CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-3 text-sm">
                <p>{{ metric.formula }}</p>
                <dl class="grid gap-x-6 gap-y-2 sm:grid-cols-2">
                    <div>
                        <dt class="text-muted-foreground">Versi</dt>
                        <dd class="font-medium">{{ metric.version }}</dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Kelas</dt>
                        <dd>
                            <Badge variant="secondary" :title="metricClassHints[metric.class]">
                                {{ metricClassLabels[metric.class] }}
                            </Badge>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Pemilik bawaan</dt>
                        <dd class="font-medium">{{ ownerRoleLabels[metric.owner_role] ?? metric.owner_role }}</dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Kesegaran</dt>
                        <dd class="font-medium">
                            {{
                                metric.freshness === 'live'
                                    ? 'Dibaca langsung dari sumber'
                                    : 'Dari periode payroll yang sudah dikunci'
                            }}
                        </dd>
                    </div>
                </dl>
            </CardContent>
        </Card>
    </div>
</template>
