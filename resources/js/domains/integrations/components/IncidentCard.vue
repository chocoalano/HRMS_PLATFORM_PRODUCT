<script setup lang="ts">
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDateTime } from '@/shared/lib/format';
import { useIncidentStep } from '../composables/useIncidents';
import { availableSteps, NOTE_MAX } from '../schemas/incident';
import {
    incidentStatusLabels,
    incidentStatusTones,
    referenceKindLabels,
    severityMeanings,
    stepHints,
    stepLabels,
} from '../schemas/labels';
import type { Incident, Phase } from '../types';

/**
 * An incident and the steps still ahead of it. The clock of the service level is drawn only for a half
 * whose target was agreed; with none, there is no clock to run or to overrun.
 */
const props = defineProps<{ tenant: string; incident: Incident }>();

const { form, asking, note, problem, acknowledge, ask, submit } = useIncidentStep(props.tenant);
const steps = computed(() => availableSteps(props.incident));
const clocked = computed(() => props.incident.clock.respond !== null || props.incident.clock.restore !== null);
const halves = computed(
    () =>
        [
            ['Respons', props.incident.clock.respond],
            ['Pemulihan', props.incident.clock.restore],
        ] as [string, Phase | null][],
);

function verdict(phase: Phase): { label: string; tone: 'default' | 'secondary' | 'destructive' | 'outline' } {
    if (phase.done_at) {
        return phase.breached
            ? { label: 'Selesai terlambat', tone: 'secondary' }
            : { label: 'Terpenuhi', tone: 'default' };
    }

    return phase.breached ? { label: 'Melewati target', tone: 'destructive' } : { label: 'Berjalan', tone: 'outline' };
}
</script>

<template>
    <Card>
        <CardHeader>
            <div class="flex flex-wrap items-center gap-2">
                <h3 class="text-base font-medium">{{ incident.title }}</h3>
                <Badge variant="outline">{{ incident.severity }}</Badge>
                <span class="text-sm text-muted-foreground">{{ severityMeanings[incident.severity] }}</span>
                <Badge :variant="incidentStatusTones[incident.status]">{{
                    incidentStatusLabels[incident.status]
                }}</Badge>
            </div>
            <CardDescription>
                Dibuka {{ formatDateTime(incident.opened_at) }}
                <template v-if="incident.automatic"> · Dibuka otomatis karena antrean gagal menumpuk</template>
                <template v-else-if="incident.opened_by"> · Dibuka oleh {{ incident.opened_by }}</template>
                <template v-if="incident.responded_by"> · Diakui oleh {{ incident.responded_by }}</template>
                <template v-if="incident.resolved_by"> · Diselesaikan oleh {{ incident.resolved_by }}</template>
                <template v-if="incident.reference">
                    · {{ referenceKindLabels[incident.reference.kind] }} {{ incident.reference.id }}</template
                >
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-3 text-sm">
            <p v-if="incident.mitigation" class="rounded-md border bg-muted/40 p-3">
                <span class="font-medium">Catatan mitigasi</span>
                <span v-if="incident.mitigated_at" class="text-muted-foreground">
                    · {{ formatDateTime(incident.mitigated_at) }}</span
                >
                <span class="block">{{ incident.mitigation }}</span>
            </p>
            <p v-if="incident.resolution" class="rounded-md border bg-muted/40 p-3">
                <span class="font-medium">Catatan penyelesaian</span>
                <span v-if="incident.resolved_at" class="text-muted-foreground">
                    · {{ formatDateTime(incident.resolved_at) }}</span
                >
                <span class="block">{{ incident.resolution }}</span>
            </p>

            <div v-if="clocked" class="flex flex-col gap-1">
                <p class="font-medium">Jam SLA</p>
                <template v-for="[name, phase] in halves" :key="name">
                    <p v-if="phase" class="flex flex-wrap items-center gap-2">
                        <span>{{ name }} dalam {{ phase.target_minutes }} menit</span>
                        <span class="text-muted-foreground">tenggat {{ formatDateTime(phase.due_at) }}</span>
                        <Badge :variant="verdict(phase).tone">{{ verdict(phase).label }}</Badge>
                    </p>
                </template>
            </div>

            <div v-if="steps.length" class="flex flex-wrap gap-2">
                <template v-for="step in steps" :key="step">
                    <Button
                        v-if="step === 'acknowledge'"
                        size="sm"
                        variant="outline"
                        :disabled="form.processing"
                        @click="acknowledge(incident.id)"
                    >
                        {{ stepLabels[step] }}
                    </Button>
                    <Button v-else size="sm" variant="outline" @click="ask(step, incident.id)">
                        {{ stepLabels[step] }}
                    </Button>
                </template>
            </div>
        </CardContent>

        <ConfirmDialog
            :open="asking !== null"
            :title="asking ? `${stepLabels[asking.step]} insiden?` : ''"
            :description="asking ? stepHints[asking.step] : ''"
            :confirm-label="asking ? stepLabels[asking.step] : 'Simpan'"
            :processing="form.processing"
            @update:open="asking = $event ? asking : null"
            @confirm="submit"
        >
            <FormField
                :id="`incident-${incident.id}-note`"
                v-slot="field"
                label="Catatan"
                required
                :error="problem ?? (form.errors as Record<string, string | undefined>).note"
                :hint="`Apa yang dilakukan atau yang mengakhirinya. Paling banyak ${NOTE_MAX} karakter.`"
            >
                <Textarea
                    :id="`incident-${incident.id}-note`"
                    v-model="note"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
        </ConfirmDialog>
    </Card>
</template>
