<script setup lang="ts">
import { Head, Link, usePage } from '@inertiajs/vue3';
import { ChevronLeftIcon } from '@lucide/vue';
import { computed } from 'vue';

const props = defineProps<{
    title: string;
    description?: string;
    /** The browser tab's title when it should differ from the heading. */
    headTitle?: string;
    /** The page one level up, shown above the heading. */
    back?: { href: string; label: string };
}>();

const page = usePage();
const documentTitle = computed(() => `${props.headTitle ?? props.title} · ${page.props.appName}`);
</script>

<template>
    <Head :title="documentTitle" />

    <header class="mb-6 flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
        <div class="flex min-w-0 flex-col gap-1">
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
</template>
