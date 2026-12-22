<script setup lang="ts">
import { CircleCheckIcon, CircleDashedIcon, CircleXIcon, ClockIcon } from '@lucide/vue';
import { computed } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { statusLabels } from '../schemas/labels';
import type { EmployeeStatus } from '../types';

const props = defineProps<{
    status: EmployeeStatus;
    /** The server's label, where the page has one. */
    label?: string;
}>();

// A quiet outline badge, with the state carried by its icon and words.
const tones = {
    active: { icon: CircleCheckIcon, color: 'text-emerald-600 dark:text-emerald-500' },
    inactive: { icon: CircleDashedIcon, color: 'text-muted-foreground' },
    terminated: { icon: CircleXIcon, color: 'text-destructive' },
    resigned: { icon: CircleXIcon, color: 'text-muted-foreground' },
    incoming: { icon: ClockIcon, color: 'text-sky-600 dark:text-sky-400' },
};

const text = computed(() => props.label ?? statusLabels[props.status]);
</script>

<template>
    <Badge variant="outline" class="bg-background text-muted-foreground">
        <component :is="tones[status].icon" aria-hidden="true" :class="tones[status].color" />
        {{ text }}
    </Badge>
</template>
