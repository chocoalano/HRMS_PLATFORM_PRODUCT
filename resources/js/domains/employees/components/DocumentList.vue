<script setup lang="ts">
import { formatDate, formatNumber } from '@/shared/lib/format';
import { documentKindLabels } from '../schemas/labels';
import type { EmployeeDocument } from '../types';

defineProps<{ documents: EmployeeDocument[] }>();

function size(bytes: number) {
    const kilobytes = Math.max(1, Math.round(bytes / 1024));

    return kilobytes < 1024 ? `${kilobytes} KB` : `${formatNumber(kilobytes / 1024, { maximumFractionDigits: 1 })} MB`;
}
</script>

<template>
    <ul v-if="documents.length" class="flex flex-col divide-y">
        <li
            v-for="document in documents"
            :key="document.id"
            class="flex flex-wrap items-center justify-between gap-3 py-3 first:pt-0"
        >
            <div class="flex min-w-0 flex-col gap-0.5">
                <p class="text-sm font-medium">{{ documentKindLabels[document.kind] }}</p>
                <p class="text-sm break-all text-muted-foreground">{{ document.name }} · {{ size(document.size) }}</p>
                <p v-if="document.expires_on" class="text-sm">Berlaku sampai {{ formatDate(document.expires_on) }}</p>
            </div>
            <div class="flex flex-wrap gap-2">
                <slot name="actions" :document="document" />
            </div>
        </li>
    </ul>
    <p v-else class="text-sm text-muted-foreground">Belum ada dokumen.</p>
</template>
