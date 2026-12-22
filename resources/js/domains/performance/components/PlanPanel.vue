<script setup lang="ts">
import { PlusIcon, SendIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from '@/shared/components/ui/empty';
import { Progress } from '@/shared/components/ui/progress';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate } from '@/shared/lib/format';
import { useCheckin, useGoalEditor, usePlanActions } from '../composables/useGoals';
import { bar, percent, planStatusLabels, planVariant } from '../schemas/performance';
import type { ParentOption, Plan } from '../types/performance';
import CheckinDialog from './CheckinDialog.vue';
import GoalDialog from './GoalDialog.vue';
import GoalList from './GoalList.vue';

/** One person's set of goals: written by them, answered by their manager. */
const props = defineProps<{
    tenant: string;
    cycle: number;
    plan: Plan;
    parents: ParentOption[];
    /** Whether the person looking is the one the goals are of. */
    mine: boolean;
}>();

const editor = useGoalEditor(props.tenant);
const actions = usePlanActions(props.tenant);
const checkin = useCheckin(props.tenant);
const { returning, refusal, noteError, answer, form } = actions;
const { removing } = editor;

const asking = computed({ get: () => removing.value !== null, set: (now) => !now && (removing.value = null) });
const canSubmit = computed(
    () => props.plan.can_edit && (props.plan.status === 'draft' || props.plan.status === 'returned'),
);
const reviewLabels = { submitted: 'Dikirim', approved: 'Disetujui', returned: 'Dikembalikan' };

const where = () => ({ cycle: props.cycle, level: 'individual' as const, employee: props.plan.employee_id });
</script>

<template>
    <div class="flex min-w-0 flex-col gap-4">
        <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
        <Notice v-if="plan.status === 'returned' && plan.note" tone="warning" title="Dikembalikan untuk diperbaiki">
            {{ plan.note }}
        </Notice>
        <Notice v-else-if="plan.status === 'approved' && plan.note" tone="info" title="Catatan persetujuan">
            {{ plan.note }}
        </Notice>

        <Card data-tour="ringkasan">
            <CardContent class="flex flex-col gap-3">
                <div class="flex flex-wrap items-center justify-between gap-2">
                    <span class="flex flex-wrap items-center gap-2">
                        <Badge :variant="planVariant(plan.status)">{{ planStatusLabels[plan.status] }}</Badge>
                        <span class="text-sm" :class="{ 'text-destructive': plan.total_weight !== 100 }">
                            Jumlah bobot {{ plan.total_weight }}%
                        </span>
                        <span v-if="plan.manager" class="text-sm text-muted-foreground"
                            >Atasan: {{ plan.manager }}</span
                        >
                        <span v-else class="text-sm text-muted-foreground">Belum punya atasan di struktur</span>
                    </span>
                    <span class="flex flex-wrap items-center gap-2">
                        <Button v-if="plan.can_edit" data-tour="tambah" variant="outline" @click="editor.open(where())">
                            <PlusIcon aria-hidden="true" />
                            Tambah target
                        </Button>
                        <Button
                            v-if="canSubmit"
                            data-tour="kirim"
                            :disabled="form.processing || plan.total_weight !== 100"
                            :aria-busy="form.processing"
                            @click="actions.submit(cycle, plan.employee_id)"
                        >
                            <Spinner v-if="form.processing" />
                            <SendIcon v-else aria-hidden="true" />
                            Kirim ke atasan
                        </Button>
                        <template v-if="plan.can_decide">
                            <Button variant="outline" @click="actions.askToReturn">Kembalikan</Button>
                            <Button
                                :disabled="answer.processing"
                                :aria-busy="answer.processing"
                                @click="actions.decide(cycle, plan.employee_id, true)"
                            >
                                <Spinner v-if="answer.processing" />
                                Setujui
                            </Button>
                        </template>
                    </span>
                </div>
                <div class="flex items-center gap-3 text-sm">
                    <span class="shrink-0 text-muted-foreground">Capaian</span>
                    <Progress :model-value="bar(plan.progress)" aria-label="Capaian keseluruhan" />
                    <span class="shrink-0 font-medium">{{ percent(plan.progress) }}</span>
                </div>
            </CardContent>
        </Card>

        <Empty v-if="!plan.goals.length">
            <EmptyHeader>
                <EmptyTitle>Belum ada target</EmptyTitle>
                <EmptyDescription>
                    {{
                        plan.can_edit
                            ? 'Tambahkan target dengan bobot yang berjumlah 100, lalu kirim ke atasan.'
                            : 'Target belum ditulis.'
                    }}
                </EmptyDescription>
            </EmptyHeader>
        </Empty>
        <GoalList
            v-else
            weighted
            :goals="plan.goals"
            :can-edit="plan.can_edit"
            :can-check-in="plan.can_check_in"
            @edit="(goal) => editor.open(where(), goal)"
            @remove="(goal) => (removing = goal)"
            @check-in="checkin.ask"
        />

        <Card v-if="plan.reviews.length">
            <CardHeader><h2 class="text-base font-medium">Riwayat persetujuan</h2></CardHeader>
            <CardContent>
                <ol class="divide-y text-sm">
                    <li v-for="(review, at) in plan.reviews" :key="at" class="py-2 first:pt-0 last:pb-0">
                        <span class="font-medium">{{ reviewLabels[review.action] }}</span>
                        <span class="text-muted-foreground">
                            oleh {{ review.actor }}, {{ formatDate(review.on.slice(0, 10)) }}
                        </span>
                        <span v-if="review.note" class="block break-words">{{ review.note }}</span>
                        <span class="block break-words text-muted-foreground">
                            {{ review.goals.map((one) => `${one.title} (${one.weight}%)`).join(', ') }}
                        </span>
                    </li>
                </ol>
            </CardContent>
        </Card>

        <GoalDialog :editor="editor" :parents="parents" />
        <CheckinDialog :checkin="checkin" />
        <ConfirmDialog
            v-model:open="asking"
            title="Hapus target?"
            :description="`${removing?.title} dihapus dari daftar ${mine ? 'Anda' : plan.name}.`"
            confirm-label="Hapus target"
            destructive
            @confirm="editor.remove"
        />
        <ConfirmDialog
            v-model:open="returning"
            title="Kembalikan target?"
            :description="`${plan.name} diminta memperbaiki target lalu mengirimnya lagi.`"
            confirm-label="Kembalikan"
            :processing="answer.processing"
            @confirm="actions.decide(cycle, plan.employee_id, false)"
        >
            <FormField id="return-note" v-slot="field" label="Apa yang perlu diperbaiki" required :error="noteError">
                <Textarea
                    id="return-note"
                    v-model="answer.note"
                    maxlength="500"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
        </ConfirmDialog>
    </div>
</template>
