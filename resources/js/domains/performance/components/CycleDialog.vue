<script setup lang="ts">
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { DatePicker } from '@/shared/components/ui/date-picker';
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
import type { useCycleForm } from '../composables/useCycles';
import { cadenceLabels, options, scopeLabels } from '../schemas/performance';

const props = defineProps<{
    editor: ReturnType<typeof useCycleForm>;
    departments: string[];
    branches: string[];
}>();

const { form, editing, cycle, frozen, errorOf, refusal, toggleScope, save } = props.editor;

const scopes = options(scopeLabels);
const cadences = options(cadenceLabels);
const names = computed(() => (form.scope_kind === 'departments' ? props.departments : props.branches));

const shares = [
    { field: 'manager_weight', label: 'Atasan' },
    { field: 'self_weight', label: 'Diri sendiri' },
    { field: 'peer_weight', label: 'Rekan' },
    { field: 'subordinate_weight', label: 'Bawahan' },
] as const;
</script>

<template>
    <Dialog v-model:open="editing">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader>
                <DialogTitle>{{ cycle ? 'Ubah siklus' : 'Siklus baru' }}</DialogTitle>
                <DialogDescription>
                    {{
                        frozen
                            ? 'Sesudah dibuka, hanya nama, tanggal selesai, dan frekuensi check-in yang bisa diubah.'
                            : 'Pengaturan bisa diubah sampai siklus dibuka.'
                    }}
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <FormField id="cy-name" v-slot="field" label="Nama siklus" required :error="errorOf('name')">
                    <Input
                        id="cy-name"
                        v-model="form.name"
                        maxlength="120"
                        placeholder="Mis. Semester 1 2027"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-3">
                    <FormField id="cy-start" v-slot="field" label="Mulai" required :error="errorOf('starts_on')">
                        <DatePicker
                            id="cy-start"
                            v-model="form.starts_on"
                            :disabled="frozen"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cy-end" v-slot="field" label="Selesai" required :error="errorOf('ends_on')">
                        <DatePicker id="cy-end" v-model="form.ends_on" :aria-describedby="field.describedby" />
                    </FormField>
                    <FormField
                        id="cy-join"
                        v-slot="field"
                        label="Masuk paling lambat"
                        hint="Yang masuk sesudahnya tidak ikut."
                        required
                        :error="errorOf('join_until')"
                    >
                        <DatePicker
                            id="cy-join"
                            v-model="form.join_until"
                            :disabled="frozen"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <FormField id="cy-scope" v-slot="field" label="Peserta" :error="errorOf('scope_kind')">
                        <OptionSelect
                            id="cy-scope"
                            :model-value="form.scope_kind"
                            class="w-full"
                            :options="scopes"
                            :disabled="frozen"
                            :aria-describedby="field.describedby"
                            @update:model-value="
                                (value) => {
                                    form.scope_kind = value as typeof form.scope_kind;
                                    form.scope_names = [];
                                }
                            "
                        />
                    </FormField>
                    <FormField id="cy-cadence" v-slot="field" label="Check-in" :error="errorOf('cadence')">
                        <OptionSelect
                            id="cy-cadence"
                            v-model="form.cadence"
                            class="w-full"
                            :options="cadences"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div
                    role="group"
                    aria-labelledby="cy-scope"
                    v-if="form.scope_kind !== 'all'"
                    class="flex flex-col gap-2"
                >
                    <p id="cy-scope" class="text-sm font-medium">
                        {{ form.scope_kind === 'departments' ? 'Departemen' : 'Cabang' }} yang ikut
                    </p>
                    <ul class="max-h-40 overflow-y-auto rounded-lg border p-2">
                        <li v-for="(name, at) in names" :key="name" class="flex items-center gap-3 px-1 py-1.5">
                            <Checkbox
                                :id="`cy-scope-${at}`"
                                :model-value="form.scope_names.includes(name)"
                                :disabled="frozen"
                                @update:model-value="(on) => toggleScope(name, on === true)"
                            />
                            <Label :for="`cy-scope-${at}`" class="font-normal">{{ name }}</Label>
                        </li>
                        <li v-if="!names.length" class="px-1 py-1.5 text-sm text-muted-foreground">
                            Belum ada di data karyawan.
                        </li>
                    </ul>
                    <p v-if="errorOf('scope_names')" class="text-sm text-destructive">{{ errorOf('scope_names') }}</p>
                </div>

                <div role="group" aria-labelledby="cy-final-weights" class="grid grid-cols-2 gap-4">
                    <p id="cy-final-weights" class="col-span-full -mb-2 text-sm font-medium">Bobot nilai akhir (%)</p>
                    <FormField id="cy-kpi" v-slot="field" label="KPI/OKR" :error="errorOf('kpi_weight')">
                        <Input
                            id="cy-kpi"
                            v-model="form.kpi_weight"
                            inputmode="numeric"
                            maxlength="3"
                            :disabled="frozen"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="cy-competency"
                        v-slot="field"
                        label="Kompetensi"
                        :error="errorOf('competency_weight')"
                    >
                        <Input
                            id="cy-competency"
                            v-model="form.competency_weight"
                            inputmode="numeric"
                            maxlength="3"
                            :disabled="frozen"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div role="group" aria-labelledby="cy-rater-weights" class="grid grid-cols-2 gap-4 sm:grid-cols-4">
                    <p id="cy-rater-weights" class="col-span-full -mb-2 text-sm font-medium">
                        Bobot penilai pada kompetensi (%)
                    </p>
                    <FormField
                        v-for="share in shares"
                        :id="`cy-${share.field}`"
                        :key="share.field"
                        v-slot="field"
                        :label="share.label"
                        :error="errorOf(share.field)"
                    >
                        <Input
                            :id="`cy-${share.field}`"
                            v-model="form[share.field]"
                            inputmode="numeric"
                            maxlength="3"
                            :disabled="frozen"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <FormField
                        id="cy-threshold"
                        v-slot="field"
                        label="Ambang anonimitas"
                        hint="Jawaban rekan atau bawahan baru ditampilkan sekurangnya dari sebanyak ini."
                        :error="errorOf('anonymity_threshold')"
                    >
                        <Input
                            id="cy-threshold"
                            v-model="form.anonymity_threshold"
                            inputmode="numeric"
                            maxlength="2"
                            :disabled="frozen"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="cy-cap"
                        v-slot="field"
                        label="Batas capaian target (%)"
                        hint="Capaian di atas batas ini dihitung sebesar batasnya."
                        :error="errorOf('achievement_cap')"
                    >
                        <Input
                            id="cy-cap"
                            v-model="form.achievement_cap"
                            inputmode="numeric"
                            maxlength="3"
                            :disabled="frozen"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div role="group" aria-labelledby="cy-scale" class="flex flex-col gap-2">
                    <p id="cy-scale" class="text-sm font-medium">Arti skala 1 sampai 5</p>
                    <div v-for="(_, at) in form.scale_labels" :key="at" class="flex items-center gap-2">
                        <span class="w-4 shrink-0 text-sm text-muted-foreground">{{ at + 1 }}</span>
                        <Input
                            v-model="form.scale_labels[at]"
                            maxlength="40"
                            :disabled="frozen"
                            :aria-label="`Arti skala ${at + 1}`"
                        />
                    </div>
                    <p v-if="errorOf('scale_labels')" class="text-sm text-destructive">{{ errorOf('scale_labels') }}</p>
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
