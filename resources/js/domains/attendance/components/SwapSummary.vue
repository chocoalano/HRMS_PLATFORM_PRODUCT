<script setup lang="ts">
import { formatDay } from '@/shared/lib/format';
import type { Swap } from '../types';

/** Who gives which shift for which, and why. */
defineProps<{ swap: Swap }>();
</script>

<template>
    <div class="min-w-0">
        <dl class="grid gap-1 text-sm sm:grid-cols-2">
            <div>
                <dt class="font-medium break-words">{{ swap.requester }}</dt>
                <dd class="text-muted-foreground">
                    {{ formatDay(swap.requester_date) }} · {{ swap.requester_shift ?? 'Jadwal sudah dihapus' }}
                </dd>
            </div>
            <div>
                <dt class="font-medium break-words">{{ swap.colleague }}</dt>
                <dd class="text-muted-foreground">
                    {{ formatDay(swap.colleague_date) }} · {{ swap.colleague_shift ?? 'Jadwal sudah dihapus' }}
                </dd>
            </div>
        </dl>
        <p class="mt-1 text-sm break-words">{{ swap.reason }}</p>
        <p v-if="swap.note" class="text-sm break-words">Catatan peninjau: {{ swap.note }}</p>
    </div>
</template>
