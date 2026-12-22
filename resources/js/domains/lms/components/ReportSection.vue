<script setup lang="ts">
import { DownloadIcon } from '@lucide/vue';

import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';

/** One report with its CSV file. */
defineProps<{ title: string; file: string; empty?: boolean; hint?: string }>();
</script>

<template>
    <Card>
        <CardHeader class="flex flex-row flex-wrap items-center justify-between gap-2">
            <h2 class="text-base font-medium">{{ title }}</h2>
            <Button as-child variant="outline" size="sm">
                <a :href="file" download :aria-label="`Unduh CSV ${title}`">
                    <DownloadIcon aria-hidden="true" />
                    CSV
                </a>
            </Button>
        </CardHeader>
        <CardContent class="flex flex-col gap-3">
            <p v-if="hint" class="text-sm text-muted-foreground">{{ hint }}</p>
            <p v-if="empty" class="text-sm text-muted-foreground" role="status">Belum ada data.</p>
            <slot v-else />
        </CardContent>
    </Card>
</template>
