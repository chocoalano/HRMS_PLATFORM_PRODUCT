<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDateTime } from '@/shared/lib/format';
import { useFindingDecision } from '../composables/useGovernance';
import { findingTrail } from '../schemas/audit';
import { findingStatusLabels, severityLabels, severityTones } from '../schemas/labels';
import type { AuditCan, Finding } from '../types';

/** One thing the watch over access found, and how it was dealt with. Only whoever keeps the trail may decide. */
const props = defineProps<{ finding: Finding; tenant: string; can: AuditCan }>();

const { form, problems, decide } = useFindingDecision(props.tenant, props.finding.id);
const noteError = computed(() => problems.value.note ?? form.errors.note);
const decidable = computed(() => props.can.manage && props.finding.status === 'open');
</script>

<template>
    <Card>
        <CardHeader>
            <div class="flex flex-wrap items-center gap-2">
                <CardTitle class="text-base">{{ finding.rule_label }}</CardTitle>
                <Badge :variant="severityTones[finding.severity]">{{ severityLabels[finding.severity] }}</Badge>
                <Badge :variant="finding.status === 'open' ? 'secondary' : 'outline'">{{
                    findingStatusLabels[finding.status]
                }}</Badge>
            </div>
            <CardDescription>
                <Link :href="findingTrail(finding)" class="underline-offset-4 hover:underline">{{
                    finding.actor.name ?? 'Akun yang sudah dihapus'
                }}</Link>
                · {{ formatDateTime(finding.window_start) }} sampai {{ formatDateTime(finding.window_end) }}
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4 text-sm">
            <p>
                {{ finding.count }} kejadian dalam jendela ini, bertumpu pada {{ finding.evidence }} baris bukti di
                jejak audit. Ditemukan {{ formatDateTime(finding.detected_at) }}.
            </p>

            <p v-if="finding.status !== 'open'" class="rounded-md border bg-muted/40 p-3">
                <span class="font-medium">{{ findingStatusLabels[finding.status] }}</span>
                <template v-if="finding.handled_by"> oleh {{ finding.handled_by }}</template>
                <template v-if="finding.handled_at"> pada {{ formatDateTime(finding.handled_at) }}</template>
                <span v-if="finding.note" class="block text-muted-foreground">{{ finding.note }}</span>
            </p>

            <form v-if="decidable" class="flex flex-col gap-3" @submit.prevent>
                <FormField
                    :id="`finding-${finding.id}-note`"
                    v-slot="field"
                    label="Catatan penanganan"
                    required
                    :error="noteError"
                    hint="Apa yang dicek dan apa hasilnya. Catatan ini tersimpan bersama temuan."
                >
                    <Textarea
                        :id="`finding-${finding.id}-note`"
                        v-model="form.note"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-wrap gap-2">
                    <Button
                        type="button"
                        :disabled="form.processing"
                        :aria-busy="form.processing"
                        @click="decide('acknowledge')"
                    >
                        <Spinner v-if="form.processing" />
                        Akui
                    </Button>
                    <Button type="button" variant="outline" :disabled="form.processing" @click="decide('dismiss')">
                        Abaikan
                    </Button>
                </div>
            </form>
        </CardContent>
    </Card>
</template>
