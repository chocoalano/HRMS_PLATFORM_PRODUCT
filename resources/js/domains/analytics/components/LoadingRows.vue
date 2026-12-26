<script setup lang="ts">
import { Skeleton } from '@/shared/components/ui/skeleton';

/** What is drawn while a list is still on its way. */
withDefaults(defineProps<{ rows?: number; label?: string }>(), { rows: 3, label: 'Memuat data' });
</script>

<template>
    <div role="status" aria-busy="true" class="flex flex-col gap-2">
        <span class="sr-only">{{ label }}</span>
        <Skeleton v-for="row in rows" :key="row" class="h-10 w-full" />
    </div>
</template>
