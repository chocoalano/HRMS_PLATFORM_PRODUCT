<script setup lang="ts">
import { computed, ref } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { formatDate, formatDayOf } from '@/shared/lib/format';
import { genderLabels, historyFieldLabels, statusLabels } from '../schemas/labels';
import type { EmployeeStatus, Gender, HistoryEntry } from '../types';

const props = defineProps<{ entries: HistoryEntry[] }>();

/** How many are shown before the rest are asked for. */
const FIRST = 5;
const all = ref(false);
const shown = computed(() => (all.value ? props.entries : props.entries.slice(0, FIRST)));

const sources = { form: 'Formulir', import: 'Impor', profile: 'Profil', system: 'Terjadwal' };

function read(field: string, value: string | null) {
    if (value === null) {
        return 'kosong';
    }
    if (field === 'status') {
        return statusLabels[value as EmployeeStatus] ?? value;
    }
    if (field === 'gender') {
        return genderLabels[value as Gender] ?? value;
    }

    return field === 'birth_date' || field === 'hire_date' ? formatDate(value) : value;
}

/** "Jabatan: Staf → Supervisor", or only the name for what the history never repeats. */
function line({ field, before, after }: HistoryEntry['changes'][number]) {
    const label = historyFieldLabels[field] ?? field;
    if (before === null && after === null) {
        return label;
    }

    return `${label}: ${read(field, before)} → ${read(field, after)}`;
}
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Riwayat perubahan</h2>
            <CardDescription
                >Apa yang berubah, sejak kapan berlaku, alasannya, dan siapa yang mengubah.</CardDescription
            >
        </CardHeader>
        <CardContent class="flex flex-col gap-3">
            <ol v-if="entries.length" class="flex flex-col divide-y">
                <li v-for="entry in shown" :key="entry.id" class="flex flex-col gap-1 py-3 first:pt-0">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <p class="text-sm font-medium">Berlaku {{ formatDate(entry.effective_date) }}</p>
                        <Badge variant="secondary">{{ sources[entry.source] }}</Badge>
                    </div>
                    <p class="text-sm break-words">{{ entry.reason }}</p>
                    <ul class="flex flex-col gap-0.5 text-sm break-words text-muted-foreground">
                        <li v-for="change in entry.changes" :key="change.field">{{ line(change) }}</li>
                    </ul>
                    <p class="text-xs text-muted-foreground">
                        {{ entry.actor ?? 'Sistem' }} · dicatat {{ formatDayOf(entry.created_at) }}
                    </p>
                </li>
            </ol>
            <p v-else class="text-sm text-muted-foreground">Belum ada perubahan yang tercatat.</p>
            <Button v-if="entries.length > FIRST" variant="ghost" size="sm" class="self-start" @click="all = !all">
                {{ all ? 'Ringkas' : `Tampilkan semua (${entries.length})` }}
            </Button>
        </CardContent>
    </Card>
</template>
