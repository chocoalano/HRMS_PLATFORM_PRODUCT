<script setup lang="ts">
import { Head, Link, usePage } from '@inertiajs/vue3';
import { ChevronLeftIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageGuide from '@/shared/components/layout/PageGuide.vue';
import PageTour from '@/shared/components/layout/PageTour.vue';
import type { TourStep } from '@/shared/composables/useTour';

const props = defineProps<{
    title: string;
    description?: string;
    /** The browser tab's title when it should differ from the heading. */
    headTitle?: string;
    /** The page one level up, shown above the heading. */
    back?: { href: string; label: string };
    /** How to use the page, step by step, and what its tour points at. `id` names the page. */
    guide?: { id: string; steps: string[]; tour?: TourStep[] };
}>();

const page = usePage();
const documentTitle = computed(() => `${props.headTitle ?? props.title} · ${page.props.appName}`);
// Set by a write that succeeded. `AppLayout` announces it; this shows it under the heading.
/** A page's own stops, between what the page is for and where the written steps are. */
const stops = computed<TourStep[]>(() =>
    props.guide?.tour
        ? [
              { target: 'judul', title: props.title, text: props.description ?? 'Kenali bagian-bagian halaman ini.' },
              ...props.guide.tour,
              {
                  target: 'panduan',
                  title: 'Butuh penjelasan lagi?',
                  text: 'Langkah tertulisnya ada di kotak ini, dan tombol Tur halaman ini mengulang tur.',
              },
          ]
        : [],
);
const walk = ref<InstanceType<typeof PageTour>>();
const toast = computed(() => (typeof page.flash.toast === 'string' ? page.flash.toast : null));
</script>

<template>
    <Head :title="documentTitle" />

    <header class="mb-6 flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
        <div class="flex min-w-0 flex-col gap-1" data-tour="judul">
            <Link
                v-if="back"
                :href="back.href"
                class="-ml-1 inline-flex w-fit items-center gap-1 rounded-sm px-1 text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                <ChevronLeftIcon aria-hidden="true" class="size-4" />
                {{ back.label }}
            </Link>
            <h1 class="text-2xl font-semibold tracking-tight text-balance">{{ title }}</h1>
            <p v-if="description" class="max-w-prose text-sm text-muted-foreground">{{ description }}</p>
        </div>
        <div v-if="$slots.actions" class="flex shrink-0 flex-wrap items-center gap-2">
            <slot name="actions" />
        </div>
    </header>

    <Notice v-if="toast" tone="success" role="none" class="mb-6">{{ toast }}</Notice>
    <PageGuide
        v-if="guide"
        :id="guide.id"
        :key="guide.id"
        :steps="guide.steps"
        :tour="stops.length > 0"
        @tour="walk?.start()"
    />
    <PageTour v-if="guide?.tour" :id="guide.id" ref="walk" :key="guide.id" :steps="stops" />
</template>
