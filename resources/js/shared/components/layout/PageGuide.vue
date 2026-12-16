<script setup lang="ts">
import { useStorage } from '@vueuse/core';
import { ChevronDownIcon, InfoIcon, RouteIcon } from '@lucide/vue';

import { Button } from '@/shared/components/ui/button';
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/shared/components/ui/collapsible';

const props = defineProps<{
    /** Names the page, so that each remembers whether its guide was closed. */
    id: string;
    steps: string[];
    /** The page has a tour that can be asked for. */
    tour?: boolean;
}>();
defineEmits<{ tour: [] }>();

const open = useStorage(`panduan:${props.id}`, true);
</script>

<template>
    <Collapsible v-model:open="open" class="mb-6 rounded-lg border bg-muted/40 print:hidden">
        <div class="flex flex-wrap items-center gap-x-2" data-tour="panduan">
            <CollapsibleTrigger as-child>
                <Button
                    type="button"
                    variant="ghost"
                    class="h-auto min-w-max flex-1 justify-start gap-2 px-4 py-3 aria-expanded:bg-transparent aria-expanded:hover:bg-muted"
                >
                    <InfoIcon aria-hidden="true" class="text-primary" />
                    Cara menggunakan halaman ini
                    <ChevronDownIcon
                        aria-hidden="true"
                        class="ml-auto text-muted-foreground transition-transform"
                        :class="{ 'rotate-180': open }"
                    />
                </Button>
            </CollapsibleTrigger>
            <Button
                v-if="tour"
                type="button"
                variant="outline"
                size="sm"
                class="mr-2 ml-2 sm:ml-0"
                @click="$emit('tour')"
            >
                <RouteIcon aria-hidden="true" />
                Tur halaman ini
            </Button>
        </div>
        <CollapsibleContent>
            <ol class="flex max-w-prose list-decimal flex-col gap-1.5 pr-4 pb-4 pl-10 text-sm marker:text-primary">
                <li v-for="step in steps" :key="step">{{ step }}</li>
            </ol>
        </CollapsibleContent>
    </Collapsible>
</template>
