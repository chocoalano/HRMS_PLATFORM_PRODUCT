<script setup lang="ts">
import { useElementBounding } from '@vueuse/core';
import { computed, onMounted, ref, watch, type ComponentPublicInstance } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { Popover, PopoverAnchor, PopoverContent } from '@/shared/components/ui/popover';
import { useTour, type TourStep } from '@/shared/composables/useTour';

const props = defineProps<{
    /** Names the page, so that each remembers whether its tour was seen. */
    id: string;
    steps: TourStep[];
}>();

const tour = useTour(props.id, () => props.steps);
const { current, index, total } = tour;

const box = useElementBounding(computed(() => current.value?.element));
const spotlight = computed(() => ({
    top: `${box.top.value - 6}px`,
    left: `${box.left.value - 6}px`,
    width: `${box.width.value + 12}px`,
    height: `${box.height.value + 12}px`,
}));

watch(current, (step) => {
    step?.element.scrollIntoView({
        block: step.element.offsetHeight > window.innerHeight / 2 ? 'start' : 'center',
        inline: 'nearest',
    });
});

const forward = ref<ComponentPublicInstance>();

/** Enter walks the tour: without this the first button in the box would take the focus. */
function focusForward(event: Event) {
    event.preventDefault();
    (forward.value?.$el as HTMLElement | undefined)?.focus();
}

onMounted(tour.offer);
defineExpose({ start: tour.start });
</script>

<template>
    <Popover v-if="current" :open="true" modal @update:open="(open) => !open && tour.close()">
        <PopoverAnchor :reference="current.element" />
        <PopoverContent
            class="w-80 gap-3"
            side="bottom"
            :side-offset="14"
            :collision-padding="12"
            prioritize-position
            aria-labelledby="tur-judul"
            @open-auto-focus="focusForward"
            @interact-outside.prevent
        >
            <div aria-live="polite" class="flex flex-col gap-1">
                <p class="text-xs text-muted-foreground">Langkah {{ index + 1 }} dari {{ total }}</p>
                <h2 id="tur-judul" class="text-base font-medium">{{ current.title }}</h2>
                <p class="text-muted-foreground">{{ current.text }}</p>
            </div>
            <div class="flex items-center justify-end gap-2">
                <Button v-if="index > 0" type="button" variant="ghost" size="sm" @click="tour.back">Kembali</Button>
                <Button ref="forward" type="button" size="sm" @click="tour.next">
                    {{ index + 1 < total ? 'Lanjut' : 'Selesai' }}
                </Button>
            </div>
            <div class="flex justify-between gap-2 border-t pt-2">
                <Button type="button" variant="link" size="xs" class="px-0" @click="tour.close">Lewati</Button>
                <Button type="button" variant="link" size="xs" class="px-0 text-muted-foreground" @click="tour.mute">
                    Jangan tampilkan tur lagi
                </Button>
            </div>
        </PopoverContent>
    </Popover>
    <Teleport v-if="current" to="body">
        <div
            aria-hidden="true"
            class="pointer-events-none fixed z-40 rounded-lg shadow-[0_0_0_100vmax_rgb(0_0_0/0.55)] ring-2 ring-primary"
            :style="spotlight"
        />
    </Teleport>
</template>
