<script setup lang="ts">
import { SearchIcon } from '@lucide/vue';

import { Input } from '@/shared/components/ui/input';
import { Tabs, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';

/** Filter tabs and a search box above a list. */
defineProps<{
    filters: { value: string; label: string; count?: number }[];
    filter: string;
    query: string;
    placeholder: string;
}>();

defineEmits<{ 'update:filter': [value: unknown]; 'update:query': [value: string | number] }>();
</script>

<template>
    <div class="flex flex-wrap items-center justify-between gap-3">
        <Tabs :model-value="filter" class="max-w-full" @update:model-value="$emit('update:filter', $event)">
            <TabsList class="h-auto! max-w-full flex-wrap justify-start">
                <TabsTrigger v-for="item in filters" :key="item.value" :value="item.value" class="h-8 flex-none px-3">
                    {{ item.label }}
                    <span v-if="item.count !== undefined" class="text-xs text-muted-foreground">{{ item.count }}</span>
                </TabsTrigger>
            </TabsList>
        </Tabs>

        <div class="flex w-full flex-wrap items-center gap-2 sm:w-auto">
            <slot name="extra" />
            <div class="relative w-full sm:w-64">
                <SearchIcon
                    aria-hidden="true"
                    class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
                />
                <Input
                    type="search"
                    class="bg-background pl-9"
                    autocomplete="off"
                    maxlength="100"
                    :aria-label="placeholder"
                    :placeholder="placeholder"
                    :model-value="query"
                    @update:model-value="$emit('update:query', $event)"
                />
            </div>
        </div>
    </div>
</template>
