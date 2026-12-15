<script setup lang="ts">
import { CircleCheckIcon, CircleDashedIcon } from '@lucide/vue';
import { computed } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { formatDateTime } from '@/shared/lib/format';
import { useOffboarding } from '../composables/useOffboarding';
import { offboardingHint, offboardingLabels } from '../schemas/labels';
import type { OffboardingLine } from '../types';

const props = defineProps<{
    tenant: string;
    employeeId: number;
    lines: OffboardingLine[];
    canUpdate: boolean;
}>();

const { tick, untick, confirm, withdraw } = useOffboarding(props.tenant, () => props.employeeId);

const done = computed(() => props.lines.filter((line) => line.done).length);
</script>

<template>
    <Card>
        <CardHeader class="flex flex-wrap items-center justify-between gap-2">
            <h2 class="text-base font-medium">Penyelesaian keluar</h2>
            <p class="text-sm text-muted-foreground tabular-nums">{{ done }} dari {{ lines.length }} selesai</p>
            <CardDescription class="w-full">
                Yang harus beres setelah karyawan berhenti. Aset, akses, dan bawahan tercentang sendiri dari data.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <ul class="divide-y rounded-lg border">
                <li v-for="line in lines" :key="line.key" class="flex flex-wrap items-center gap-3 px-3 py-2.5">
                    <CircleCheckIcon v-if="line.done" aria-hidden="true" class="size-5 shrink-0 text-primary" />
                    <CircleDashedIcon v-else aria-hidden="true" class="size-5 shrink-0 text-muted-foreground" />
                    <div class="flex min-w-48 flex-1 flex-col gap-0.5">
                        <p class="text-sm font-medium">
                            {{ offboardingLabels[line.key] }}
                            <span class="sr-only">: {{ line.done ? 'selesai' : 'belum selesai' }}</span>
                        </p>
                        <p v-if="!line.done" class="text-sm text-muted-foreground">{{ offboardingHint(line) }}</p>
                        <p v-else-if="line.ticked_by && line.ticked_at" class="text-sm text-muted-foreground">
                            Ditandai {{ line.ticked_by }}, {{ formatDateTime(line.ticked_at) }}
                        </p>
                    </div>
                    <template v-if="canUpdate && line.manual">
                        <Button
                            v-if="line.done"
                            variant="ghost"
                            size="sm"
                            :disabled="untick.processing"
                            :aria-label="`Batalkan tanda ${offboardingLabels[line.key]}`"
                            @click="withdraw(line.key)"
                        >
                            Batalkan tanda
                        </Button>
                        <Button
                            v-else
                            variant="outline"
                            size="sm"
                            :disabled="tick.processing"
                            :aria-label="`Tandai selesai ${offboardingLabels[line.key]}`"
                            @click="confirm(line.key)"
                        >
                            Tandai selesai
                        </Button>
                    </template>
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
