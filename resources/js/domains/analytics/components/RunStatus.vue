<script setup lang="ts">
import { CheckIcon, CircleAlertIcon, ClockIcon, FileXIcon, XIcon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { Spinner } from '@/shared/components/ui/spinner';
import { runStatusLabels, runStatusTones } from '../schemas/labels';
import { isWorking } from '../schemas/report';
import type { RunStatusName } from '../types';

/** Where a run stands, announced as it changes. `polling` is whether the page is still asking. */
defineProps<{ status: RunStatusName; error?: string | null; polling?: boolean }>();

const icons = {
    queued: ClockIcon,
    running: ClockIcon,
    succeeded: CheckIcon,
    failed: CircleAlertIcon,
    expired: FileXIcon,
    cancelled: XIcon,
} as const;
</script>

<template>
    <div role="status" aria-live="polite" :aria-busy="polling || isWorking(status)" class="flex flex-col gap-1">
        <Badge :variant="runStatusTones[status]" class="w-fit">
            <Spinner v-if="isWorking(status)" aria-hidden="true" />
            <component :is="icons[status]" v-else aria-hidden="true" />
            {{ runStatusLabels[status] }}
        </Badge>
        <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
    </div>
</template>
