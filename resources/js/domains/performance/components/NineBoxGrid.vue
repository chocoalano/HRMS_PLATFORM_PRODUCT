<script setup lang="ts">
import { computed } from 'vue';

import { bandHint, boxMeaning, boxName, boxOrder, score } from '../schemas/performance';
import type { ScoreRow } from '../types/performance';

/** The nine boxes with who is in each, and who cannot be placed yet. */
const props = defineProps<{ rows: ScoreRow[] }>();

const inBox = (box: number) => props.rows.filter((one) => one.box_number === box);
const unplaced = computed(() => props.rows.filter((one) => one.box_number === null));
const why = (one: ScoreRow) =>
    one.final_score === null ? 'belum punya skor' : one.final_potential === null ? 'belum punya potensi' : '';
</script>

<template>
    <div class="flex min-w-0 flex-col gap-3">
        <p class="text-sm text-muted-foreground">Ke kanan: kinerja. Ke atas: potensi. {{ bandHint }}</p>
        <ul class="grid gap-2 sm:grid-cols-3">
            <li v-for="box in boxOrder" :key="box" class="flex min-w-0 flex-col gap-1 rounded-lg border p-3">
                <h3 class="text-sm font-medium break-words">{{ boxName(box) }} ({{ inBox(box).length }})</h3>
                <p class="text-xs text-muted-foreground">{{ boxMeaning(box) }}</p>
                <ul v-if="inBox(box).length" class="flex flex-col gap-1">
                    <li v-for="one in inBox(box)" :key="one.employee_id" class="text-sm break-words">
                        {{ one.name }} <span class="text-muted-foreground">· {{ score(one.final_score) }}</span>
                    </li>
                </ul>
            </li>
        </ul>
        <div v-if="unplaced.length" class="flex flex-col gap-1">
            <h3 class="text-sm font-medium">Belum dipetakan ({{ unplaced.length }})</h3>
            <ul class="flex flex-col gap-1">
                <li v-for="one in unplaced" :key="one.employee_id" class="text-sm break-words">
                    {{ one.name }} <span class="text-muted-foreground">· {{ why(one) }}</span>
                </li>
            </ul>
        </div>
    </div>
</template>
