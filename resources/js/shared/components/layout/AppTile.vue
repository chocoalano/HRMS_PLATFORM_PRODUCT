<script setup lang="ts">
import { UsersRoundIcon } from '@lucide/vue';
import { cn } from 'cn';
import type { HTMLAttributes } from 'vue';

const props = defineProps<{ class?: HTMLAttributes['class'] }>();
</script>

<template>
    <!-- The icon the platform's launcher shows for this application. -->
    <span
        aria-hidden="true"
        :class="
            cn(
                'flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground',
                props.class,
            )
        "
    >
        <UsersRoundIcon class="size-4" />
    </span>
</template>
