<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { CheckIcon, DownloadIcon } from '@lucide/vue';
import { computed, watch } from 'vue';

import { payrollRoutes } from '@/domains/payroll';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate, formatRupiah } from '@/shared/lib/format';
import { onboardingRoutes } from '../api/onboarding';
import { useTaskActions } from '../composables/useOnboarding';
import { ordered, taskGroupLabels } from '../schemas/onboarding';
import type { Assignee, OnboardingTask } from '../types/onboarding';

const props = defineProps<{
    tenant: string;
    tasks: OnboardingTask[];
    /** Set where recruitment's keeper gives tasks away: who may do technical and facility work. */
    assignees?: Assignee[];
    /** Anyone working here may be given the manager's part. */
    managers?: Assignee[];
    /** Say whose onboarding each task belongs to. */
    named?: boolean;
    /** Whether the person may enter pay into payroll. */
    paying?: boolean;
}>();

const { form, finishing, fileError, noteError, refusal, ask, confirm, close, assign } = useTaskActions(props.tenant);
const shown = computed(() => ordered(props.tasks));
const open = computed({ get: () => finishing.value !== null, set: (now) => !now && close() });

// The page is told again once a task is done, so a dialog never outlives what it was about.
watch(
    () => props.tasks,
    () => {
        if (finishing.value && props.tasks.find((task) => task.id === finishing.value?.id)?.done) close();
    },
);

function choices(task: OnboardingTask) {
    const people = (task.group === 'manager' ? props.managers : props.assignees) ?? [];

    return [
        { value: '', label: 'Belum ditentukan' },
        ...people.map((one) => ({ value: String(one.id), label: `${one.name} (${one.number})` })),
    ];
}

const assignable = (task: OnboardingTask) => Boolean(props.assignees) && !task.done && task.group !== 'employee';
</script>

<template>
    <Notice v-if="refusal" tone="danger" class="mb-3">{{ refusal }}</Notice>

    <ul class="divide-y">
        <li v-for="task in shown" :key="task.id" class="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
            <div class="flex flex-col gap-2 sm:flex-row sm:items-start sm:justify-between">
                <div class="flex min-w-0 flex-col gap-1">
                    <span class="flex flex-wrap items-center gap-2">
                        <span class="min-w-0 font-medium break-words">{{ task.title }}</span>
                        <Badge v-if="task.done">Selesai</Badge>
                        <Badge v-else-if="task.late" variant="destructive">Terlambat</Badge>
                        <Badge variant="outline">{{ taskGroupLabels[task.group] }}</Badge>
                    </span>
                    <span class="text-sm break-words text-muted-foreground">
                        <template v-if="named">{{ task.employee }} · </template>
                        Tenggat {{ formatDate(task.due_on) }}
                        <template v-if="task.owner"> · {{ task.owner }}</template>
                        <template v-if="task.requires_evidence && !task.done"> · perlu bukti</template>
                    </span>
                    <span v-if="task.amount !== null" class="text-sm">
                        Gaji pokok {{ formatRupiah(task.amount) }} berlaku {{ formatDate(task.start_date) }}
                    </span>
                    <span v-if="!task.done && task.waiting.length" class="text-sm break-words text-muted-foreground">
                        Menunggu: {{ task.waiting.join(', ') }}
                    </span>
                    <p v-if="task.note" class="text-sm break-words whitespace-pre-line">{{ task.note }}</p>
                </div>
                <div class="flex shrink-0 flex-wrap items-center gap-2">
                    <Button v-if="task.evidence_name" as-child variant="outline" size="sm">
                        <a :href="onboardingRoutes.evidence(task.id)" download>
                            <DownloadIcon aria-hidden="true" />
                            Bukti
                        </a>
                    </Button>
                    <Button v-if="task.kind === 'salary' && !task.done && paying" as-child variant="outline" size="sm">
                        <Link :href="payrollRoutes.page">Buka payroll</Link>
                    </Button>
                    <Button
                        v-if="!task.done"
                        size="sm"
                        :disabled="task.waiting.length > 0"
                        :aria-label="`Selesaikan: ${task.title}`"
                        @click="ask(task)"
                    >
                        <CheckIcon aria-hidden="true" />
                        Selesaikan
                    </Button>
                </div>
            </div>
            <div v-if="assignable(task)" class="max-w-sm">
                <OptionSelect
                    class="w-full"
                    size="sm"
                    :aria-label="`Penanggung jawab: ${task.title}`"
                    :model-value="task.owner_employee_id ? String(task.owner_employee_id) : ''"
                    :options="choices(task)"
                    @update:model-value="(owner) => assign(task, owner)"
                />
            </div>
        </li>
    </ul>

    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Selesaikan tugas</DialogTitle>
                <DialogDescription>{{ finishing?.title }} · {{ finishing?.employee }}</DialogDescription>
            </DialogHeader>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="confirm">
                <FormField
                    id="tk-file"
                    v-slot="field"
                    label="Berkas bukti"
                    hint="PDF, PNG, atau JPG, paling besar 5 MB."
                    :error="fileError"
                    :required="finishing?.requires_evidence"
                >
                    <FilePicker
                        id="tk-file"
                        v-model="form.file"
                        accept=".pdf,.png,.jpg,.jpeg"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="tk-note" v-slot="field" label="Catatan" :error="noteError">
                    <Textarea
                        id="tk-note"
                        v-model="form.note"
                        maxlength="500"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="close">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Tandai selesai
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
