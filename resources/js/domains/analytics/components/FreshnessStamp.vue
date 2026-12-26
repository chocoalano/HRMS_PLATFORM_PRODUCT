<script setup lang="ts">
import { computed } from 'vue';

import { formatDateTime, formatNumber } from '@/shared/lib/format';
import { datasetLabels } from '../schemas/labels';
import { spanText } from '../schemas/dashboard';
import type { Days, Readout } from '../types';

/** When the rows were read, over which days, and where from: what lets two figures that differ be traced. */
const props = defineProps<{ asOf: string; source: Readout['source']; period?: Days }>();

const dataset = computed(() => datasetLabels[props.source.dataset] ?? props.source.dataset);
</script>

<template>
    <p class="text-xs text-muted-foreground">
        <span v-if="period">Periode {{ spanText(period) }}. </span>
        <span>Dibaca {{ formatDateTime(asOf) }}.</span>
        <span> Sumber: {{ dataset }} ({{ formatNumber(source.rows) }} baris).</span>
        <span v-if="source.snapshot"> Snapshot payroll: {{ source.snapshot }}.</span>
    </p>
</template>
