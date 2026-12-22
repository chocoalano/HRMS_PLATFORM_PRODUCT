<script setup lang="ts">
import { CalendarCogIcon, CalendarPlusIcon, ClipboardPenIcon, DownloadIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { pipelineRoutes } from '../api/pipeline';
import { useCallOff } from '../composables/usePipeline';
import type { Interview } from '../types/pipeline';
import RescheduleDialog from './RescheduleDialog.vue';
import ScorecardDialog from './ScorecardDialog.vue';

const props = defineProps<{ tenant: string; interviews: Interview[] }>();

const { form, asking, refusal, confirm } = useCallOff(props.tenant);
const scoring = ref<number | null>(null);
const scored = computed(() => props.interviews.find((one) => one.id === scoring.value && one.can_score));
const moving = ref<number | null>(null);
const moved = computed(() => props.interviews.find((one) => one.id === moving.value && one.can_move));
/** An interviewer who was not given the permission to score cannot hand anything in. */
const unable = computed(() =>
    props.interviews.some(
        (one) =>
            one.mine && !one.cancelled && !one.can_score && one.interviewers.some((other) => other.scored === false),
    ),
);
</script>

<template>
    <Card data-tour="wawancara">
        <CardHeader>
            <h2 class="text-base font-medium">Wawancara</h2>
            <CardDescription>Jam mengikuti zona waktu perusahaan.</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <p v-if="!interviews.length" class="flex items-center gap-2 text-sm text-muted-foreground">
                <CalendarPlusIcon aria-hidden="true" class="size-4" />
                Belum ada wawancara.
            </p>
            <ul v-else class="divide-y">
                <li v-for="one in interviews" :key="one.id" class="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <span class="text-sm font-medium" :class="one.cancelled && 'line-through'">
                            {{ one.starts_at }} sampai {{ one.ends }}
                        </span>
                        <Badge v-if="one.cancelled" variant="destructive">Dibatalkan</Badge>
                        <Badge v-else-if="one.mine" variant="outline">Anda pewawancara</Badge>
                    </div>
                    <p class="text-sm break-words">{{ one.place }}</p>
                    <p v-if="one.note" class="text-sm break-words whitespace-pre-line text-muted-foreground">
                        {{ one.note }}
                    </p>
                    <p class="text-sm break-words text-muted-foreground">
                        Pewawancara:
                        <template v-for="(person, index) in one.interviewers" :key="person.id">
                            {{ person.name
                            }}<template v-if="person.scored !== null && !one.cancelled">
                                ({{ person.scored ? 'sudah menilai' : 'belum menilai' }})</template
                            ><template v-if="index < one.interviewers.length - 1">, </template>
                        </template>
                    </p>
                    <p class="text-sm break-words text-muted-foreground">
                        Dinilai: {{ one.criteria.map((criterion) => criterion.name).join(', ') }}
                    </p>
                    <div v-if="!one.cancelled" class="flex flex-wrap gap-2">
                        <Button v-if="one.can_score" size="sm" @click="scoring = one.id">
                            <ClipboardPenIcon aria-hidden="true" />
                            Isi penilaian
                        </Button>
                        <Button as-child variant="outline" size="sm">
                            <a :href="pipelineRoutes.calendar(one.id)" download>
                                <DownloadIcon aria-hidden="true" />
                                Undangan .ics
                            </a>
                        </Button>
                        <Button v-if="one.can_move" variant="outline" size="sm" @click="moving = one.id">
                            <CalendarCogIcon aria-hidden="true" />
                            Ubah jadwal
                        </Button>
                        <Button v-if="one.can_cancel" variant="ghost" size="sm" @click="asking = one.id">
                            Batalkan wawancara
                        </Button>
                    </div>
                </li>
            </ul>
            <Notice v-if="unable" tone="warning">
                Anda tercatat sebagai pewawancara tetapi belum punya izin menilai kandidat. Minta izinnya kepada HR.
            </Notice>
        </CardContent>
    </Card>

    <ScorecardDialog v-if="scored" :key="scored.id" :tenant="tenant" :interview="scored" @close="scoring = null" />

    <RescheduleDialog v-if="moved" :key="moved.id" :tenant="tenant" :interview="moved" @close="moving = null" />

    <ConfirmDialog
        :open="asking !== null"
        title="Batalkan wawancara?"
        description="Pewawancara diberi tahu dan tidak lagi melihat lamaran ini lewat wawancara tersebut."
        confirm-label="Batalkan wawancara"
        destructive
        :processing="form.processing"
        @update:open="(open) => !open && (asking = null)"
        @confirm="confirm"
    />
</template>
