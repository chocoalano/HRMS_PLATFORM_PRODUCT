<script setup lang="ts">
import { formatDate } from '@/shared/lib/format';
import { potentialLabels, score } from '../schemas/performance';
import type { Change, Level } from '../types/performance';

/** What the committee changed and why, the newest first. */
defineProps<{ changes: Change[] }>();

const potential = (level: Level | null) => (level ? potentialLabels[level].toLowerCase() : 'belum ada');
</script>

<template>
    <p v-if="!changes.length" class="text-sm text-muted-foreground" role="status">Belum pernah diubah.</p>
    <ul v-else class="divide-y">
        <li v-for="(one, place) in changes" :key="place" class="flex flex-col gap-1 py-2 text-sm">
            <span class="text-muted-foreground">{{ formatDate(one.made_on) }} · {{ one.by }}</span>
            <span>
                Skor {{ score(one.score_before) }} menjadi {{ score(one.score_after) }}
                <template v-if="one.potential_before !== one.potential_after">
                    · potensi {{ potential(one.potential_before) }} menjadi {{ potential(one.potential_after) }}
                </template>
            </span>
            <span class="break-words">Alasan: {{ one.reason }}</span>
        </li>
    </ul>
</template>
