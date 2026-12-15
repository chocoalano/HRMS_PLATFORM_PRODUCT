<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { formatDay } from '@/shared/lib/format';
import { attendanceRoutes } from '../api/routes';
import { correctionLabels } from '../schemas/labels';
import type { Correction } from '../types';

const props = defineProps<{ tenant: string; corrections: Correction[] }>();

const removal = useForm({ tenant: props.tenant });

function withdraw(id: number) {
    removal.delete(attendanceRoutes.correction(id), { preserveScroll: true });
}
</script>

<template>
    <ul class="divide-y">
        <li v-for="one in corrections" :key="one.id" class="flex flex-wrap items-center justify-between gap-2 py-3">
            <div class="min-w-0">
                <p class="font-medium">{{ formatDay(one.date) }}</p>
                <p class="text-sm">Masuk {{ one.clock_in ?? '—' }} · Pulang {{ one.clock_out ?? '—' }}</p>
                <p class="text-sm break-words text-muted-foreground">{{ one.reason }}</p>
                <p v-if="one.note" class="text-sm break-words">Catatan peninjau: {{ one.note }}</p>
            </div>
            <div class="flex items-center gap-2">
                <Badge :variant="one.status === 'rejected' ? 'destructive' : 'outline'">
                    {{ correctionLabels[one.status] }}
                </Badge>
                <Button
                    v-if="one.status === 'pending'"
                    size="sm"
                    variant="outline"
                    :disabled="removal.processing"
                    @click="withdraw(one.id)"
                >
                    Tarik
                </Button>
            </div>
        </li>
    </ul>
</template>
