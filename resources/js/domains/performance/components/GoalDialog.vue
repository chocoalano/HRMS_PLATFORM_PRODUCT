<script setup lang="ts">
import { PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import type { useGoalEditor } from '../composables/useGoals';
import { blankMeasure, directionLabels, kindLabels, levelLabels, options, readAs } from '../schemas/performance';
import type { ParentOption } from '../types/performance';

const props = defineProps<{
    editor: ReturnType<typeof useGoalEditor>;
    parents: ParentOption[];
    departments?: string[];
}>();

const { form, editing, adding, level, errorOf, refusal, save } = props.editor;

const kinds = options(kindLabels);
const directions = options(directionLabels);
const departmentOptions = computed(() => (props.departments ?? []).map((name) => ({ value: name, label: name })));
/** A department goal hangs under a company one; a person's under that or their department's. */
const parentOptions = computed(() => {
    const above = props.parents.filter((one) => level.value === 'individual' || one.level === 'company');

    return [
        { value: '', label: 'Tidak ada' },
        ...above.map((one) => ({
            value: String(one.id),
            label: `${levelLabels[one.level]}${one.department ? ` ${one.department}` : ''}: ${one.title}`,
        })),
    ];
});
const measures = computed(() => (form.kind === 'kpi' ? form.measures.slice(0, 1) : form.measures));

const addMeasure = () => (form.measures = [...form.measures, blankMeasure()]);
const dropMeasure = (at: number) => (form.measures = form.measures.filter((_, place) => place !== at));
</script>

<template>
    <Dialog v-model:open="editing">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader>
                <DialogTitle>{{ adding ? 'Target baru' : 'Ubah target' }}</DialogTitle>
                <DialogDescription>
                    Target {{ levelLabels[level].toLowerCase() }}.
                    <template v-if="level === 'individual'">
                        Mengubah target yang sudah disetujui membuatnya perlu disetujui lagi.
                    </template>
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <FormField id="goal-title" v-slot="field" label="Judul" required :error="errorOf('title')">
                    <Input
                        id="goal-title"
                        v-model="form.title"
                        maxlength="150"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <FormField id="goal-kind" v-slot="field" label="Jenis" required :error="errorOf('kind')">
                        <OptionSelect
                            id="goal-kind"
                            v-model="form.kind"
                            class="w-full"
                            :options="kinds"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        v-if="level === 'individual'"
                        id="goal-weight"
                        v-slot="field"
                        label="Bobot (%)"
                        hint="Jumlah bobot semua target harus 100 saat dikirim."
                        required
                        :error="errorOf('weight')"
                    >
                        <Input
                            id="goal-weight"
                            v-model="form.weight"
                            inputmode="numeric"
                            maxlength="3"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        v-if="level === 'department'"
                        id="goal-department"
                        v-slot="field"
                        label="Departemen"
                        required
                        :error="errorOf('department')"
                    >
                        <OptionSelect
                            id="goal-department"
                            v-model="form.department"
                            class="w-full"
                            :options="departmentOptions"
                            :disabled="!adding"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField
                    v-if="level !== 'company'"
                    id="goal-parent"
                    v-slot="field"
                    label="Mendukung target"
                    :error="errorOf('parent_id')"
                >
                    <OptionSelect
                        id="goal-parent"
                        v-model="form.parent_id"
                        class="w-full"
                        :options="parentOptions"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="goal-description" v-slot="field" label="Penjelasan" :error="errorOf('description')">
                    <Textarea
                        id="goal-description"
                        v-model="form.description"
                        maxlength="1000"
                        :aria-describedby="field.describedby"
                    />
                </FormField>

                <div role="group" aria-labelledby="goal-measures" class="flex flex-col gap-3">
                    <p id="goal-measures" class="text-sm font-medium">
                        {{ form.kind === 'kpi' ? 'Ukuran' : 'Hasil kunci' }}
                    </p>
                    <div v-for="(measure, at) in measures" :key="at" class="flex flex-col gap-3 rounded-lg border p-3">
                        <div v-if="form.kind === 'okr'" class="flex items-center gap-2">
                            <Input
                                v-model="measure.title"
                                maxlength="150"
                                placeholder="Nama hasil kunci"
                                :aria-label="`Nama hasil kunci ${at + 1}`"
                            />
                            <Button
                                v-if="form.measures.length > 1"
                                type="button"
                                variant="ghost"
                                size="icon-sm"
                                :aria-label="`Hapus hasil kunci ${at + 1}`"
                                @click="dropMeasure(at)"
                            >
                                <Trash2Icon aria-hidden="true" />
                            </Button>
                        </div>
                        <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
                            <OptionSelect
                                v-model="measure.direction"
                                class="w-full"
                                :options="directions"
                                :aria-label="`Arah ukuran ${at + 1}`"
                            />
                            <template v-if="measure.direction !== 'binary'">
                                <Input
                                    v-model="measure.target"
                                    inputmode="decimal"
                                    maxlength="22"
                                    placeholder="Target, mis. 95 atau 4,5"
                                    :aria-label="`Angka target ${at + 1}`"
                                />
                                <Input
                                    v-model="measure.unit"
                                    maxlength="30"
                                    placeholder="Satuan, mis. % atau jam"
                                    :aria-label="`Satuan ${at + 1}`"
                                />
                            </template>
                        </div>
                        <p v-if="measure.direction !== 'binary'" class="text-xs text-muted-foreground">
                            {{ readAs(measure.target) ?? 'Titik memisahkan ribuan, koma untuk desimal.' }}
                        </p>
                    </div>
                    <p v-if="errorOf('measures')" class="text-sm text-destructive">{{ errorOf('measures') }}</p>
                    <Button
                        v-if="form.kind === 'okr' && form.measures.length < 10"
                        type="button"
                        variant="outline"
                        size="sm"
                        class="w-fit"
                        @click="addMeasure"
                    >
                        <PlusIcon aria-hidden="true" />
                        Tambah hasil kunci
                    </Button>
                </div>

                <DialogFooter>
                    <Button type="button" variant="ghost" @click="editing = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
