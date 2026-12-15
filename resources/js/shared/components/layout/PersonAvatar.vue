<script setup lang="ts">
import { cn } from 'cn';
import type { HTMLAttributes } from 'vue';

import { Avatar, AvatarFallback } from '@/shared/components/ui/avatar';
import { initials } from '@/shared/lib/utils';

const props = defineProps<{ name: string; class?: HTMLAttributes['class'] }>();
</script>

<template>
    <!-- The name is always written next to it. -->
    <Avatar aria-hidden="true" :class="cn('size-9', props.class)">
        <AvatarFallback class="text-xs font-medium">{{ initials(name) }}</AvatarFallback>
    </Avatar>
</template>
