<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { cn } from 'cn';
import type { Component } from 'vue';

import { Card, CardAction, CardDescription, CardFooter, CardHeader, CardTitle } from '@/shared/components/ui/card';

const props = withDefaults(
    defineProps<{
        label: string;
        value: number | string;
        /** What the number means; a bare figure tells nobody anything. */
        hint: string;
        icon: Component;
        tone?: 'default' | 'warning' | 'danger';
        href?: string;
    }>(),
    { tone: 'default', href: undefined },
);

const tones = {
    default: 'text-muted-foreground',
    warning: 'text-amber-600 dark:text-amber-500',
    danger: 'text-destructive',
};
</script>

<template>
    <component
        :is="props.href ? Link : 'div'"
        :href="props.href"
        class="block h-full rounded-xl outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
    >
        <Card
            :class="
                cn(
                    '@container/card h-full gap-3 bg-linear-to-t from-primary/5 to-card py-4 shadow-xs sm:py-5',
                    props.href && 'transition hover:shadow-md hover:ring-ring',
                )
            "
        >
            <CardHeader
                class="gap-1.5 px-4 has-data-[slot=card-action]:grid-cols-1 sm:px-5 sm:has-data-[slot=card-action]:grid-cols-[1fr_auto]"
            >
                <CardDescription>{{ label }}</CardDescription>
                <CardTitle
                    class="text-xl font-semibold tracking-tight tabular-nums @[200px]/card:text-2xl @[240px]/card:text-3xl"
                >
                    {{ value }}
                </CardTitle>
                <CardAction class="hidden sm:block">
                    <span class="flex size-8 items-center justify-center rounded-lg border bg-background">
                        <component :is="icon" aria-hidden="true" :class="cn('size-4', tones[props.tone])" />
                    </span>
                </CardAction>
            </CardHeader>
            <CardFooter class="mt-auto px-4 text-sm text-muted-foreground sm:px-5">{{ hint }}</CardFooter>
        </Card>
    </component>
</template>
