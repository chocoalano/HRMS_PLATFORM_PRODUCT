<script setup lang="ts">
import { PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import type { useTemplates } from '../composables/useOnboarding';
import { blankItem, dueSentence, taskGroupLabels, taskKindLabels, withoutItem } from '../schemas/onboarding';
import type { Assignee, TaskGroup, TaskKind, TemplateItem } from '../types/onboarding';

const props = defineProps<{
    templates: ReturnType<typeof useTemplates>;
    departments: { id: number; name: string }[];
    assignees: Assignee[];
}>();

const { form, editing, refusal, save } = props.templates;

const departmentOptions = computed(() => [
    { value: '', label: 'Umum' },
    ...props.departments.map((one) => ({ value: String(one.id), label: one.name })),
]);
const groups = Object.entries(taskGroupLabels).map(([value, label]) => ({ value, label }));
// Salary tasks are made by a conversion, with its amount; a template does not ask for one.
const kinds = Object.entries(taskKindLabels)
    .filter(([value]) => value !== 'salary')
    .map(([value, label]) => ({ value, label }));
const owners = computed(() => [
    { value: '', label: 'Ditentukan nanti' },
    ...props.assignees.map((one) => ({ value: String(one.id), label: `${one.name} (${one.number})` })),
]);
/** The manager's part and the new person's own come with who they are. */
const givenAway = (group: TaskGroup) => group === 'hr' || group === 'it' || group === 'ga';

function regroup(item: TemplateItem, group: string) {
    item.group = group as TaskGroup;
    if (!givenAway(item.group)) item.owner_employee_id = null;
}

function waitFor(item: TemplateItem, place: number, wanted: boolean) {
    item.depends_on = wanted ? [...item.depends_on, place] : item.depends_on.filter((one) => one !== place);
}

function remove(place: number) {
    form.items = withoutItem(form.items, place);
}
</script>

<template>
    <Dialog v-model:open="editing">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader>
                <DialogTitle>{{ form.id === null ? 'Templat baru' : 'Ubah templat' }}</DialogTitle>
                <DialogDescription>
                    Berlaku untuk konversi berikutnya. Tugas yang sudah dibuat tidak berubah.
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <FormField id="tp-name" v-slot="field" label="Nama templat" required>
                        <Input id="tp-name" v-model="form.name" maxlength="120" :aria-describedby="field.describedby" />
                    </FormField>
                    <FormField
                        id="tp-department"
                        v-slot="field"
                        label="Dipakai untuk"
                        hint="Umum dipakai departemen yang tidak punya templat sendiri."
                    >
                        <OptionSelect
                            id="tp-department"
                            class="w-full"
                            :model-value="form.department_id === null ? '' : String(form.department_id)"
                            :options="departmentOptions"
                            :aria-describedby="field.describedby"
                            @update:model-value="(value) => (form.department_id = value ? Number(value) : null)"
                        />
                    </FormField>
                </div>

                <ol class="flex flex-col gap-3">
                    <li v-for="(item, at) in form.items" :key="at" class="flex flex-col gap-3 rounded-lg border p-3">
                        <div class="flex items-center justify-between gap-2">
                            <span class="text-sm font-medium">Tugas {{ at + 1 }}</span>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon-sm"
                                :aria-label="`Hapus tugas ${at + 1}`"
                                @click="remove(at + 1)"
                            >
                                <Trash2Icon aria-hidden="true" />
                            </Button>
                        </div>
                        <Input v-model="item.title" maxlength="150" :aria-label="`Judul tugas ${at + 1}`" />
                        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                            <OptionSelect
                                class="w-full"
                                :aria-label="`Kelompok tugas ${at + 1}`"
                                :model-value="item.group"
                                :options="groups"
                                @update:model-value="(value) => regroup(item, value)"
                            />
                            <OptionSelect
                                class="w-full"
                                :aria-label="`Jenis tugas ${at + 1}`"
                                :model-value="item.kind"
                                :options="kinds"
                                @update:model-value="(value) => (item.kind = value as TaskKind)"
                            />
                            <div class="flex flex-col gap-1">
                                <Input
                                    type="number"
                                    min="-90"
                                    max="365"
                                    :aria-label="`Tenggat tugas ${at + 1}, hari dari tanggal mulai`"
                                    :model-value="item.due_days"
                                    @update:model-value="(value) => (item.due_days = Number(value))"
                                />
                                <span class="text-xs text-muted-foreground">{{ dueSentence(item.due_days) }}</span>
                            </div>
                            <OptionSelect
                                v-if="givenAway(item.group)"
                                class="w-full"
                                :aria-label="`Penanggung jawab tugas ${at + 1}`"
                                :model-value="item.owner_employee_id ? String(item.owner_employee_id) : ''"
                                :options="owners"
                                @update:model-value="(value) => (item.owner_employee_id = value ? Number(value) : null)"
                            />
                        </div>
                        <div class="flex items-center gap-2">
                            <Checkbox :id="`tp-proof-${at}`" v-model="item.requires_evidence" />
                            <Label :for="`tp-proof-${at}`" class="font-normal">Wajib mengunggah bukti</Label>
                        </div>
                        <div
                            v-if="form.items.length > 1"
                            role="group"
                            :aria-label="`Prasyarat tugas ${at + 1}`"
                            class="flex flex-col gap-1"
                        >
                            <span class="mb-1 text-sm text-muted-foreground">Menunggu tugas</span>
                            <div class="flex flex-wrap gap-3">
                                <template v-for="(other, place) in form.items" :key="place">
                                    <div v-if="place !== at" class="flex items-center gap-2">
                                        <Checkbox
                                            :id="`tp-wait-${at}-${place}`"
                                            :model-value="item.depends_on.includes(place + 1)"
                                            @update:model-value="(value) => waitFor(item, place + 1, value === true)"
                                        />
                                        <Label :for="`tp-wait-${at}-${place}`" class="font-normal">
                                            {{ place + 1 }}. {{ other.title || 'Tanpa judul' }}
                                        </Label>
                                    </div>
                                </template>
                            </div>
                        </div>
                    </li>
                </ol>

                <Button
                    type="button"
                    variant="outline"
                    class="w-fit"
                    :disabled="form.items.length >= 50"
                    @click="form.items.push(blankItem())"
                >
                    <PlusIcon aria-hidden="true" />
                    Tambah tugas
                </Button>

                <DialogFooter>
                    <Button type="button" variant="outline" @click="editing = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan templat
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
