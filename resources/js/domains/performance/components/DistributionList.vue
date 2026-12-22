<script setup lang="ts">
import { score } from '../schemas/performance';
import type { Distribution } from '../types/performance';

/** The spread of each department beside the others. Nothing is forced to a curve. */
defineProps<{ rows: Distribution[] }>();
</script>

<template>
    <p v-if="!rows.length" class="text-sm text-muted-foreground" role="status">Belum ada skor untuk dibandingkan.</p>
    <ul v-else class="divide-y">
        <li v-for="one in rows" :key="one.department ?? ''" class="flex flex-col gap-1 py-2">
            <span class="font-medium break-words">{{ one.department ?? 'Tanpa departemen' }}</span>
            <span class="text-sm text-muted-foreground">
                Rata-rata mentah {{ score(one.average_raw) }} · akhir {{ score(one.average_final) }}
            </span>
            <span class="text-sm text-muted-foreground">
                Rendah {{ one.low }} · sedang {{ one.medium }} · tinggi {{ one.high }} · tanpa skor {{ one.unscored }}
            </span>
        </li>
    </ul>
</template>
