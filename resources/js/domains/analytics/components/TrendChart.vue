<script setup lang="ts">
import { computed, useId } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { describeTrend, shortMonth, trendRows, trendShape, type Frame } from '../schemas/dashboard';
import { formatAmount } from '../schemas/dashboard';
import type { TrendPoint, Unit } from '../types';
import { useChartView } from '../composables/useChartView';
import DataTableFallback from './DataTableFallback.vue';

/**
 * Twelve months as a line. An SVG of our own: a picture for the eye, with the same numbers in a table for a
 * screen reader and for whoever asks for it. A month that could not be said is an open dot on the floor
 * and breaks the line, so the gap is seen by its shape and not by its color.
 */
const props = withDefaults(defineProps<{ points: TrendPoint[]; unit: Unit; title: string; compact?: boolean }>(), {
    compact: false,
});

const tableId = `tren-${useId()}`;
const { asTable, label: toggleLabel, toggle } = useChartView();
const frame = computed<Frame>(() =>
    props.compact
        ? { width: 240, height: 56, left: 6, right: 6, top: 6, bottom: 6 }
        : { width: 640, height: 220, left: 64, right: 16, top: 16, bottom: 32 },
);
const shape = computed(() => trendShape(props.points, frame.value));
const label = computed(() => `${props.title}. ${describeTrend(props.points, props.unit)}`);
const first = computed(() => props.points[0]);
const last = computed(() => props.points[props.points.length - 1]);
</script>

<template>
    <div class="flex flex-col gap-2">
        <svg
            v-show="!asTable"
            role="img"
            :aria-label="label"
            :aria-describedby="tableId"
            :viewBox="`0 0 ${frame.width} ${frame.height}`"
            class="h-auto w-full"
            :class="compact ? 'max-h-16' : 'max-h-64'"
            data-chart="trend"
        >
            <template v-if="!compact">
                <line
                    :x1="frame.left"
                    :x2="frame.width - frame.right"
                    :y1="frame.top"
                    :y2="frame.top"
                    class="stroke-border"
                    stroke-dasharray="3 3"
                />
                <line
                    :x1="frame.left"
                    :x2="frame.width - frame.right"
                    :y1="frame.height - frame.bottom"
                    :y2="frame.height - frame.bottom"
                    class="stroke-border"
                />
                <text
                    :x="frame.left - 6"
                    :y="frame.top + 4"
                    text-anchor="end"
                    class="fill-muted-foreground text-[11px]"
                >
                    {{ formatAmount(shape.high, unit) }}
                </text>
                <text
                    :x="frame.left - 6"
                    :y="frame.height - frame.bottom + 4"
                    text-anchor="end"
                    class="fill-muted-foreground text-[11px]"
                >
                    {{ formatAmount(shape.low, unit) }}
                </text>
                <text
                    v-if="first"
                    :x="frame.left"
                    :y="frame.height - 8"
                    text-anchor="start"
                    class="fill-muted-foreground text-[11px]"
                >
                    {{ shortMonth(first.month) }}
                </text>
                <text
                    v-if="last"
                    :x="frame.width - frame.right"
                    :y="frame.height - 8"
                    text-anchor="end"
                    class="fill-muted-foreground text-[11px]"
                >
                    {{ shortMonth(last.month) }}
                </text>
            </template>
            <polyline
                v-for="(line, at) in shape.lines"
                :key="at"
                :points="line"
                fill="none"
                stroke-width="2"
                stroke-linejoin="round"
                stroke-linecap="round"
                class="stroke-chart-3"
            />
            <circle
                v-for="dot in shape.dots"
                :key="dot.month"
                :cx="dot.x"
                :cy="dot.y"
                :r="compact ? 2 : 3.5"
                :data-missing="dot.value === null"
                :class="
                    dot.value === null ? 'fill-background stroke-muted-foreground' : 'fill-chart-3 stroke-background'
                "
                :stroke-dasharray="dot.value === null ? '2 2' : undefined"
                stroke-width="1.5"
            />
        </svg>
        <DataTableFallback
            :id="tableId"
            :caption="`${title}: angka tiap bulan`"
            :columns="['Bulan', 'Angka']"
            :rows="trendRows(points, unit)"
            :visible="asTable"
        />
        <div>
            <Button
                type="button"
                :variant="compact ? 'ghost' : 'outline'"
                size="sm"
                :aria-pressed="asTable"
                @click="toggle"
            >
                {{ toggleLabel }}
            </Button>
        </div>
    </div>
</template>
