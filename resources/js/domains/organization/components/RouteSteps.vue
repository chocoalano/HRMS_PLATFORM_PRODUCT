<script setup lang="ts">
import Notice from '@/shared/components/feedback/Notice.vue';
import { problemLabels, usePeople } from '../composables/usePeople';
import type { Colleague, Route } from '../types';

const props = defineProps<{ route: Route; people: Colleague[] }>();

const { name } = usePeople(() => props.people);
</script>

<template>
    <div class="flex flex-col gap-2 text-sm">
        <ol v-if="route.steps.length" class="flex flex-col gap-1">
            <li v-for="(step, index) in route.steps" :key="step.employee_id">
                Persetujuan {{ index + 1 }}: <span class="font-medium">{{ name(step.employee_id) }}</span>
                <span v-if="step.standing_in_for !== null" class="text-muted-foreground">
                    (menggantikan {{ name(step.standing_in_for) }})
                </span>
            </li>
        </ol>
        <Notice v-if="route.problems.length" tone="warning">
            {{ route.problems.map((problem) => problemLabels[problem]).join('. ') }}.
        </Notice>
    </div>
</template>
