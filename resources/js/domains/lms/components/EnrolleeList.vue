<script setup lang="ts">
import { computed, ref } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Progress } from '@/shared/components/ui/progress';
import { formatDate } from '@/shared/lib/format';
import { lmsRoutes } from '../api/lms';
import { formatDuration, percent, quizSummary, sourceLabels, standingLabels } from '../schemas/lms';
import type { Enrollee } from '../types/lms';

const props = defineProps<{ enrollees: Enrollee[]; busy?: boolean }>();
defineEmits<{ cancel: [enrollee: Enrollee]; grant: [enrollee: Enrollee] }>();

const search = ref('');
const shown = computed(() => {
    const word = search.value.trim().toLowerCase();

    return props.enrollees.filter((one) =>
        `${one.name} ${one.number} ${one.department ?? ''}`.toLowerCase().includes(word),
    );
});
const done = computed(() => props.enrollees.filter((one) => one.status === 'done').length);
const late = computed(() => props.enrollees.filter((one) => one.status === 'overdue').length);
</script>

<template>
    <p v-if="!enrollees.length" class="text-sm text-muted-foreground">Belum ada yang ditugasi.</p>
    <div v-else class="flex flex-col gap-3">
        <p class="text-sm text-muted-foreground">
            {{ enrollees.length }} peserta · {{ done }} selesai · {{ late }} terlambat
        </p>
        <Input v-model="search" type="search" aria-label="Cari peserta" placeholder="Cari nama atau departemen" />
        <Card>
            <CardContent>
                <ul class="divide-y">
                    <li v-for="one in shown" :key="one.id" class="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
                        <div class="flex flex-wrap items-start justify-between gap-2">
                            <div class="min-w-0">
                                <p class="font-medium break-words">
                                    {{ one.name }}
                                    <span class="font-normal text-muted-foreground">({{ one.number }})</span>
                                </p>
                                <p class="text-sm break-words text-muted-foreground">
                                    {{ one.department ?? 'Tanpa departemen' }} · {{ sourceLabels[one.source] }} · versi
                                    {{ one.version }}
                                    <template v-if="one.round > 1"> · putaran {{ one.round }}</template>
                                    <template v-if="one.left"> · sudah keluar</template>
                                </p>
                            </div>
                            <Badge :variant="one.status === 'overdue' ? 'destructive' : 'outline'">
                                {{ standingLabels[one.status] }}
                            </Badge>
                        </div>
                        <Progress :model-value="percent(one.done, one.total)" :aria-label="`Kemajuan ${one.name}`" />
                        <p v-if="one.quiz" class="text-sm text-muted-foreground">{{ quizSummary(one.quiz) }}</p>
                        <div class="flex flex-wrap items-center justify-between gap-2 text-sm text-muted-foreground">
                            <span>
                                {{ one.done }}/{{ one.total }} materi · waktu belajar
                                {{ formatDuration(one.seconds) }}
                                <template v-if="one.completed_on">
                                    · selesai {{ formatDate(one.completed_on) }}</template
                                >
                                <template v-else-if="one.due_on"> · tenggat {{ formatDate(one.due_on) }}</template>
                            </span>
                            <Button v-if="one.certificate_id" as-child size="sm" variant="ghost">
                                <a
                                    :href="lmsRoutes.certificateFile(one.certificate_id)"
                                    download
                                    :aria-label="`Unduh sertifikat ${one.name}`"
                                >
                                    Sertifikat
                                </a>
                            </Button>
                            <Button
                                v-if="!one.completed_on && one.quiz?.exhausted && !one.left"
                                size="sm"
                                variant="outline"
                                :disabled="busy"
                                :aria-label="`Beri percobaan lagi untuk ${one.name}`"
                                @click="$emit('grant', one)"
                            >
                                Beri percobaan lagi
                            </Button>
                            <Button
                                v-if="!one.completed_on"
                                size="sm"
                                variant="ghost"
                                :disabled="busy"
                                :aria-label="`Batalkan penugasan ${one.name}`"
                                @click="$emit('cancel', one)"
                            >
                                Batalkan
                            </Button>
                        </div>
                    </li>
                    <li v-if="!shown.length" class="py-2 text-sm text-muted-foreground">Tidak ada yang cocok.</li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
