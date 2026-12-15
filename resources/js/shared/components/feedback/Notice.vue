<script setup lang="ts">
import { CircleAlertIcon, CircleCheckIcon, InfoIcon, TriangleAlertIcon } from '@lucide/vue';
import { cn } from 'cn';
import type { HTMLAttributes } from 'vue';

import { Alert, AlertDescription, AlertTitle } from '@/shared/components/ui/alert';

const tones = {
    info: { icon: InfoIcon, icons: '', role: 'status', variant: 'default' },
    success: {
        icon: CircleCheckIcon,
        icons: '*:[svg]:text-emerald-600 dark:*:[svg]:text-emerald-500',
        role: 'status',
        variant: 'default',
    },
    warning: {
        icon: TriangleAlertIcon,
        icons: '*:[svg]:text-amber-600 dark:*:[svg]:text-amber-500',
        role: 'status',
        variant: 'default',
    },
    danger: { icon: CircleAlertIcon, icons: '', role: 'alert', variant: 'destructive' },
} as const;

const props = withDefaults(
    defineProps<{
        tone?: keyof typeof tones;
        title?: string;
        class?: HTMLAttributes['class'];
    }>(),
    { tone: 'info', title: undefined, class: undefined },
);
</script>

<template>
    <Alert
        :role="tones[props.tone].role"
        :variant="tones[props.tone].variant"
        :class="cn(tones[props.tone].icons, props.class)"
    >
        <component :is="tones[props.tone].icon" aria-hidden="true" />
        <AlertTitle v-if="title || $slots.title">
            <slot name="title">{{ title }}</slot>
        </AlertTitle>
        <AlertDescription :class="props.tone === 'danger' ? undefined : 'text-foreground'">
            <slot />
        </AlertDescription>
    </Alert>
</template>
