<script setup lang="ts">
import { CircleAlertIcon, CircleCheckIcon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { formatDateTime } from '@/shared/lib/format';
import type { Said, Waiting } from '../types';

/** What an approver reads before answering: the checks made when it was asked, and its turns. */
const props = defineProps<{ waiting: Waiting }>();

function said(turn: Said): string {
    if (turn.approved === null) {
        return turn.level === props.waiting.level ? `Menunggu ${turn.who}` : `Lalu ${turn.who}`;
    }

    return `${turn.who} ${turn.approved ? 'menyetujui' : 'menolak'}`;
}
</script>

<template>
    <div class="grid gap-3 rounded-lg border p-3 text-sm md:grid-cols-2">
        <section v-if="waiting.checks.length" aria-label="Pemeriksaan saat diajukan">
            <h3 class="mb-1 font-medium">Pemeriksaan saat diajukan</h3>
            <ul class="flex flex-col gap-1">
                <li v-for="check in waiting.checks" :key="check.label" class="flex items-start gap-2">
                    <CircleCheckIcon v-if="check.ok" class="mt-0.5 size-4 text-muted-foreground" aria-hidden="true" />
                    <CircleAlertIcon v-else class="mt-0.5 size-4 text-destructive" aria-hidden="true" />
                    <span class="min-w-0 break-words">
                        <span class="text-muted-foreground">{{ check.label }}</span>
                        <span class="block">
                            {{ check.value }}
                            <Badge v-if="!check.ok" variant="outline" class="ml-1">Perlu dicek</Badge>
                        </span>
                    </span>
                </li>
            </ul>
        </section>
        <section aria-label="Riwayat persetujuan">
            <h3 class="mb-1 font-medium">
                Riwayat
                <span v-if="waiting.rule_version" class="text-xs font-normal text-muted-foreground">
                    Aturan versi {{ waiting.rule_version }}
                </span>
            </h3>
            <ol class="flex flex-col gap-1">
                <li v-for="turn in waiting.history" :key="turn.level">
                    <span :class="turn.approved === null ? 'text-muted-foreground' : ''">{{ said(turn) }}</span>
                    <span v-if="turn.at" class="text-xs text-muted-foreground"> · {{ formatDateTime(turn.at) }}</span>
                    <span v-if="turn.note" class="block break-words text-muted-foreground">“{{ turn.note }}”</span>
                </li>
            </ol>
        </section>
    </div>
</template>
