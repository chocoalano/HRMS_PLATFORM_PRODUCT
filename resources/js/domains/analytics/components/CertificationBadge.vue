<script setup lang="ts">
import { ShieldCheckIcon, TriangleAlertIcon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';

/** Whether a figure is certified, and at which version of its formula. It says so in words and in an icon. */
defineProps<{ certified: boolean; version: number }>();
</script>

<template>
    <Badge v-if="certified" variant="default" :data-certified="true">
        <ShieldCheckIcon aria-hidden="true" />
        Tersertifikasi · v{{ version }}
    </Badge>
    <Badge v-else variant="outline" :data-certified="false">
        <TriangleAlertIcon aria-hidden="true" />
        Belum tersertifikasi · v{{ version }}
    </Badge>
</template>
