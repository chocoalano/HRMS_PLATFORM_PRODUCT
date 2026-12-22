<script setup lang="ts">
import { groupLabels, number, score } from '../schemas/performance';
import type { CompetencyOutcome, Written } from '../types/performance';

/** Each competency with what the groups shown gave and wrote. */
defineProps<{ competencies: CompetencyOutcome[]; summaries: Written[] }>();
</script>

<template>
    <div v-for="one in competencies" :key="one.competency_id" class="flex min-w-0 flex-col gap-1">
        <h3 class="font-medium break-words">{{ one.name }} · {{ score(one.score) }}</h3>
        <p v-if="one.groups.length" class="text-sm text-muted-foreground">
            {{ one.groups.map((each) => `${groupLabels[each.group]} ${number(each.score)}`).join(' · ') }}
        </p>
        <ul v-if="one.comments.length" class="flex flex-col gap-1">
            <li v-for="(comment, place) in one.comments" :key="place" class="text-sm break-words">
                <span class="text-muted-foreground">{{ groupLabels[comment.group] }}:</span>
                {{ comment.text }}
            </li>
        </ul>
    </div>
    <div v-if="summaries.length" class="flex min-w-0 flex-col gap-1">
        <h3 class="font-medium">Catatan keseluruhan</h3>
        <ul class="flex flex-col gap-1">
            <li v-for="(one, place) in summaries" :key="place" class="text-sm break-words">
                <span class="text-muted-foreground">{{ groupLabels[one.group] }}:</span> {{ one.text }}
            </li>
        </ul>
    </div>
</template>
