<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { ArrowDownIcon, ArrowRightIcon, ArrowUpIcon, MinusIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { analyticsRoutes } from '../api/routes';
import { barsOf, changeText, headline, measureText, unitOf } from '../schemas/dashboard';
import type { Card as MetricCardData } from '../types';
import BarChart from './BarChart.vue';
import CertificationBadge from './CertificationBadge.vue';
import FreshnessStamp from './FreshnessStamp.vue';
import TrendChart from './TrendChart.vue';

/**
 * One metric: its number, how it moved from the same days of the month before, the twelve months of it,
 * the version it is certified at, when it was read and where from. A metric that broke is a card that says
 * so, and the others are not touched.
 */
const props = defineProps<{ card: MetricCardData }>();

const figure = computed(() => props.card.figure);
const unit = computed(() => (figure.value ? unitOf(figure.value.value) : null));
const change = computed(() => (figure.value?.change && unit.value ? figure.value.change : null));
const bars = computed(() => (figure.value?.value.kind === 'bars' ? barsOf(figure.value.value.bars) : []));
const showsTrend = computed(
    () => figure.value !== null && unit.value !== null && figure.value.trend.some((point) => point.value !== null),
);
const direction = computed(() => (change.value ? Math.sign(change.value.amount) : 0));
const detail = computed(() => analyticsRoutes.metric(props.card.metric));
</script>

<template>
    <Card :data-metric="card.metric" :data-state="card.state" class="h-full">
        <CardHeader class="flex flex-row flex-wrap items-start justify-between gap-2">
            <CardTitle class="text-base">{{ card.name }}</CardTitle>
            <CertificationBadge :certified="card.certified" :version="card.version" />
        </CardHeader>
        <CardContent class="flex flex-col gap-3">
            <Notice v-if="card.state === 'failed' || !figure" tone="danger" title="Angka ini gagal dimuat">
                Metrik lain tidak terpengaruh. Muat ulang halaman; bila tetap gagal, hubungi admin.
            </Notice>
            <template v-else>
                <p class="text-3xl font-semibold tracking-tight tabular-nums" data-slot="metric-value">
                    {{ measureText(figure.value) }}
                </p>
                <p v-if="figure.value.kind === 'hidden'" class="text-sm text-muted-foreground">
                    Orang yang dihitung terlalu sedikit, jadi angkanya disembunyikan untuk melindungi privasi.
                </p>
                <p v-if="change && unit && figure.earlier" class="flex items-start gap-1 text-sm" data-slot="change">
                    <ArrowUpIcon v-if="direction > 0" aria-hidden="true" class="mt-0.5 size-4 shrink-0" />
                    <ArrowDownIcon v-else-if="direction < 0" aria-hidden="true" class="mt-0.5 size-4 shrink-0" />
                    <MinusIcon v-else aria-hidden="true" class="mt-0.5 size-4 shrink-0" />
                    <span>{{ changeText(change, unit, figure.earlier) }}</span>
                </p>
                <p v-else-if="figure.earlier && headline(figure.value) !== null" class="text-sm text-muted-foreground">
                    Belum ada pembanding dari bulan lalu.
                </p>

                <TrendChart
                    v-if="showsTrend && unit"
                    :points="figure.trend"
                    :unit="unit"
                    :title="`Tren ${card.name}`"
                    compact
                />
                <BarChart
                    v-for="chart in bars"
                    :key="chart.group"
                    :bars="chart.bars"
                    :title="`${card.name}: ${chart.title}`"
                    :column="chart.title"
                    compact
                />

                <FreshnessStamp :as-of="figure.as_of" :source="figure.source" :period="figure.period" />
            </template>
            <div>
                <Button as-child variant="outline" size="sm">
                    <Link :href="detail">
                        Lihat perincian
                        <ArrowRightIcon aria-hidden="true" />
                    </Link>
                </Button>
            </div>
        </CardContent>
    </Card>
</template>
