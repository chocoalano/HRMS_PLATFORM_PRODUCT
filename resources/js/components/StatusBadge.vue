<script setup lang="ts">
import { computed } from 'vue';

import { Badge, type BadgeVariants } from '@/components/ui/badge';
import { statusLabels } from '@/lib/labels';
import type { EmployeeStatus } from '@/types';

const props = defineProps<{
    status: EmployeeStatus;
    /** The server's label, where the page has one. */
    label?: string;
}>();

const variants: Record<EmployeeStatus, BadgeVariants['variant']> = {
    active: 'secondary',
    inactive: 'outline',
    terminated: 'destructive',
};

const text = computed(() => props.label ?? statusLabels[props.status]);
</script>

<template>
    <Badge :variant="variants[status]">
        <span
            aria-hidden="true"
            class="size-1.5 rounded-full"
            :class="{
                'bg-emerald-600': status === 'active',
                'bg-muted-foreground': status === 'inactive',
                'bg-destructive': status === 'terminated',
            }"
        />
        {{ text }}
    </Badge>
</template>
