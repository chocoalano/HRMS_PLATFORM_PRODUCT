<script setup lang="ts">
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { OptionSelect } from '@/shared/components/ui/select';
import { usePotential } from '../composables/useResults';
import { options, potentialLabels } from '../schemas/performance';
import type { PotentialRow } from '../types/performance';

const props = defineProps<{ tenant: string; cycle: number; rows: PotentialRow[] }>();

const { refusal, busy, rate } = usePotential(props.tenant, () => props.cycle);
const choices = [{ value: '', label: 'Belum dinilai' }, ...options(potentialLabels)];
</script>

<template>
    <Card>
        <CardHeader class="flex flex-col gap-1">
            <h2 class="text-base font-medium">Potensi bawahan</h2>
            <p class="text-sm text-muted-foreground">
                Seberapa besar ruang tumbuhnya ke peran yang lebih luas. Diisi selama penilaian dibuka dan tidak
                terlihat oleh yang bersangkutan.
            </p>
        </CardHeader>
        <CardContent class="flex flex-col gap-3">
            <p v-if="refusal" class="text-sm text-destructive" role="alert">{{ refusal }}</p>
            <ul class="divide-y">
                <li
                    v-for="one in rows"
                    :key="one.employee_id"
                    class="flex flex-wrap items-center justify-between gap-2 py-2"
                >
                    <span class="min-w-0 break-words">
                        {{ one.name }}
                        <span v-if="one.given_by_another" class="block text-sm text-muted-foreground">
                            Sudah diisi atasan sebelumnya
                        </span>
                    </span>
                    <OptionSelect
                        :model-value="one.potential ?? ''"
                        :options="choices"
                        :disabled="busy"
                        class="w-full sm:w-48"
                        :aria-label="`Potensi ${one.name}`"
                        @update:model-value="(value) => rate(one.employee_id, value)"
                    />
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
