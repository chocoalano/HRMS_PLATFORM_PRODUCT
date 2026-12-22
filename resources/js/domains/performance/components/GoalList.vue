<script setup lang="ts">
import { PaperclipIcon, PencilIcon, PlusIcon, Trash2Icon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Progress } from '@/shared/components/ui/progress';
import { formatDate } from '@/shared/lib/format';
import { performanceRoutes } from '../api/performance';
import { bar, levelLabels, measureSentence, number, percent } from '../schemas/performance';
import type { Goal } from '../types/performance';

defineProps<{
    goals: Goal[];
    canEdit?: boolean;
    canCheckIn?: boolean;
    /** Company and department goals carry no weight. */
    weighted?: boolean;
}>();

defineEmits<{ edit: [goal: Goal]; remove: [goal: Goal]; checkIn: [goal: Goal] }>();
</script>

<template>
    <div class="flex min-w-0 flex-col gap-4">
        <Card v-for="goal in goals" :key="goal.id">
            <CardHeader class="flex flex-row flex-wrap items-start justify-between gap-2">
                <div class="flex min-w-0 flex-col gap-1">
                    <h3 class="text-base font-medium break-words">{{ goal.title }}</h3>
                    <span class="flex flex-wrap items-center gap-2">
                        <Badge variant="outline">{{ goal.kind === 'kpi' ? 'KPI' : 'OKR' }}</Badge>
                        <Badge v-if="weighted" variant="secondary">Bobot {{ goal.weight }}%</Badge>
                        <Badge v-else variant="secondary">
                            {{ levelLabels[goal.level] }}{{ goal.department ? ` · ${goal.department}` : '' }}
                        </Badge>
                    </span>
                    <p v-if="goal.parent_title" class="text-sm break-words text-muted-foreground">
                        Mendukung: {{ goal.parent_title }}
                    </p>
                </div>
                <span class="flex flex-wrap items-center gap-2">
                    <Button
                        v-if="canCheckIn"
                        size="sm"
                        :aria-label="`Check-in ${goal.title}`"
                        @click="$emit('checkIn', goal)"
                    >
                        <PlusIcon aria-hidden="true" />
                        Check-in
                    </Button>
                    <Button
                        v-if="canEdit"
                        size="sm"
                        variant="outline"
                        :aria-label="`Ubah ${goal.title}`"
                        @click="$emit('edit', goal)"
                    >
                        <PencilIcon aria-hidden="true" />
                        Ubah
                    </Button>
                    <Button
                        v-if="canEdit && !goal.checkins.length"
                        size="icon-sm"
                        variant="ghost"
                        :aria-label="`Hapus ${goal.title}`"
                        @click="$emit('remove', goal)"
                    >
                        <Trash2Icon aria-hidden="true" />
                    </Button>
                </span>
            </CardHeader>
            <CardContent class="flex flex-col gap-3 text-sm">
                <p v-if="goal.description" class="break-words whitespace-pre-line text-muted-foreground">
                    {{ goal.description }}
                </p>
                <div class="flex items-center gap-3">
                    <Progress :model-value="bar(goal.achievement)" :aria-label="`Capaian ${goal.title}`" />
                    <span class="shrink-0 font-medium">{{ percent(goal.achievement) }}</span>
                </div>
                <ul class="divide-y">
                    <li v-for="measure in goal.measures" :key="measure.id" class="py-2 first:pt-0 last:pb-0">
                        <span v-if="goal.kind === 'okr'" class="block font-medium break-words">{{
                            measure.title
                        }}</span>
                        <span class="block break-words text-muted-foreground">
                            {{ measureSentence(measure) }} · capaian {{ percent(measure.achievement) }}
                        </span>
                    </li>
                </ul>
                <div v-if="goal.checkins.length" class="flex flex-col gap-2 border-t pt-3">
                    <h4 class="font-medium">Riwayat check-in</h4>
                    <ul class="flex flex-col gap-2">
                        <li v-for="checkin in goal.checkins" :key="checkin.id" class="rounded-lg border p-3">
                            <span class="block text-muted-foreground">
                                {{ formatDate(checkin.checked_on) }} · {{ checkin.author }}
                            </span>
                            <span v-for="value in checkin.values" :key="value.title" class="block break-words">
                                {{ value.title }}: {{ number(value.value) }} {{ value.unit }}
                            </span>
                            <span v-if="checkin.note" class="block break-words whitespace-pre-line">{{
                                checkin.note
                            }}</span>
                            <a
                                v-if="checkin.evidence_name"
                                :href="performanceRoutes.evidence(checkin.id)"
                                class="mt-1 inline-flex max-w-full items-center gap-1 underline underline-offset-4"
                            >
                                <PaperclipIcon aria-hidden="true" class="size-4 shrink-0" />
                                <span class="truncate">{{ checkin.evidence_name }}</span>
                            </a>
                        </li>
                    </ul>
                </div>
            </CardContent>
        </Card>
    </div>
</template>
