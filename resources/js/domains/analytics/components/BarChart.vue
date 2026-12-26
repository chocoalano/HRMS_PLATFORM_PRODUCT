<script setup lang="ts">
import { computed, useId } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { barShares, type ChartBar } from '../schemas/dashboard';
import { useChartView } from '../composables/useChartView';
import DataTableFallback from './DataTableFallback.vue';

/**
 * Bars of a breakdown, one a row. A group of too few people has a dashed outline of no length and says
 * "<5" beside it, so what is hidden is told apart by its shape as well as its color. The same numbers are
 * in a table for a screen reader, and for whoever asks for it.
 */
const props = withDefaults(defineProps<{ bars: ChartBar[]; title: string; column?: string; compact?: boolean }>(), {
    column: 'Angka',
    compact: false,
});

const tableId = `batang-${useId()}`;
const { asTable, label: toggleLabel, toggle } = useChartView();
const row = 26;
const labelWidth = 190;
const barWidth = 330;
const width = 640;
const shares = computed(() => barShares(props.bars));
const withPeople = computed(() => props.bars.some((bar) => bar.people !== undefined));
const height = computed(() => Math.max(row, props.bars.length * row));
const label = computed(
    () =>
        `${props.title}. ${props.bars
            .map((bar) => `${bar.label}: ${bar.people !== undefined ? `${bar.people} orang, ` : ''}${bar.text}`)
            .join('; ')}.`,
);
</script>

<template>
    <div class="flex flex-col gap-2">
        <svg
            v-show="!asTable"
            role="img"
            :aria-label="label"
            :aria-describedby="tableId"
            :viewBox="`0 0 ${width} ${height}`"
            class="h-auto w-full"
            data-chart="bars"
        >
            <g v-for="(bar, at) in bars" :key="`${bar.label}-${at}`" :transform="`translate(0 ${at * row})`">
                <text x="0" :y="row / 2 + 4" class="fill-foreground text-[12px]">{{ bar.label }}</text>
                <rect
                    v-if="!bar.hidden"
                    :x="labelWidth"
                    y="5"
                    :width="Math.max(2, shares[at]! * barWidth)"
                    :height="row - 10"
                    rx="2"
                    class="fill-chart-3"
                />
                <rect
                    v-else
                    :x="labelWidth"
                    y="5"
                    width="28"
                    :height="row - 10"
                    rx="2"
                    fill="none"
                    stroke-width="1.5"
                    stroke-dasharray="3 2"
                    class="stroke-muted-foreground"
                    data-hidden="true"
                />
                <text
                    :x="labelWidth + (bar.hidden ? 36 : Math.max(2, shares[at]! * barWidth) + 8)"
                    :y="row / 2 + 4"
                    class="fill-foreground text-[12px] tabular-nums"
                >
                    {{ bar.text }}
                </text>
            </g>
        </svg>
        <DataTableFallback
            :id="tableId"
            :caption="title"
            :columns="withPeople ? ['Kelompok', 'Orang', column] : ['Kelompok', column]"
            :rows="bars.map((bar) => (withPeople ? [bar.label, bar.people ?? '', bar.text] : [bar.label, bar.text]))"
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
