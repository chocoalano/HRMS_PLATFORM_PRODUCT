<script setup lang="ts">
import { Badge } from '@/shared/components/ui/badge';
import { formatDay } from '@/shared/lib/format';
import { halfLeaveLabels, sessionLabels, sessionTones } from '../schemas/labels';
import type { Session } from '../types';

/** Days as their person reads them. */
defineProps<{ sessions: Session[]; empty: string }>();
</script>

<template>
    <p v-if="!sessions.length" class="text-sm text-muted-foreground">{{ empty }}</p>
    <ul v-else class="divide-y">
        <li
            v-for="(one, index) in sessions"
            :key="`${one.date}-${index}`"
            class="flex flex-wrap items-center justify-between gap-2 py-3"
        >
            <div class="min-w-0">
                <p class="font-medium">{{ formatDay(one.date) }}</p>
                <p class="text-sm text-muted-foreground">
                    {{ one.day_off ? 'Tidak dijadwalkan bekerja' : (one.shift ?? 'Di luar jadwal') }}
                </p>
                <p v-if="one.clock_in || one.clock_out" class="text-sm">
                    Masuk {{ one.clock_in ?? '—' }} · Pulang {{ one.clock_out ?? '—' }}
                </p>
            </div>
            <div class="flex flex-wrap items-center gap-2">
                <Badge v-if="one.half_leave" variant="secondary">{{ halfLeaveLabels[one.half_leave] }}</Badge>
                <Badge v-if="one.late_minutes" variant="destructive">Terlambat {{ one.late_minutes }} mnt</Badge>
                <Badge v-if="one.early_minutes" variant="destructive">Pulang cepat {{ one.early_minutes }} mnt</Badge>
                <Badge :variant="sessionTones[one.status]">{{ sessionLabels[one.status] }}</Badge>
            </div>
        </li>
    </ul>
</template>
