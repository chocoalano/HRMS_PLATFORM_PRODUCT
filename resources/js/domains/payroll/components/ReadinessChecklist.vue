<script setup lang="ts">
import { CircleCheckIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import type { Readiness } from '../types';

defineProps<{ readiness: Readiness }>();
</script>

<template>
    <div class="flex flex-col gap-3" data-tour="kesiapan">
        <Notice v-if="readiness.blockers.length" tone="danger" title="Selesaikan dulu sebelum dikunci">
            <ul class="list-disc pl-5">
                <li v-for="one in readiness.blockers" :key="one">{{ one }}</li>
            </ul>
        </Notice>
        <Notice v-if="readiness.warnings.length" tone="warning" title="Perlu diperhatikan">
            <ul class="list-disc pl-5">
                <li v-for="one in readiness.warnings" :key="one">{{ one }}</li>
            </ul>
        </Notice>
        <p
            v-if="!readiness.blockers.length && !readiness.warnings.length"
            class="flex items-center gap-2 text-sm text-muted-foreground"
        >
            <CircleCheckIcon class="size-4 text-emerald-600" aria-hidden="true" />
            Tidak ada pengajuan yang menggantung; periode ini siap dikunci.
        </p>
    </div>
</template>
