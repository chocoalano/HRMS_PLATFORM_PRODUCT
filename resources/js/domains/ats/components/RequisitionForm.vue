<script setup lang="ts">
import { watch } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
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
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { useRequisitionForm } from '../composables/useRequisitions';
import { reasonChoices } from '../schemas/labels';
import { rangeProblem, rupiahHint } from '../schemas/requisition';
import type { Department, Requisition } from '../types/requisition';

const props = defineProps<{
    tenant: string;
    /** The company's date, which a target may not precede. */
    today: string;
    departments: Department[];
    /** The draft being rewritten; none for a new request. */
    requisition?: Requisition;
}>();
const open = defineModel<boolean>('open', { default: false });

const { form, errorOf, start, save } = useRequisitionForm(props.tenant, props.today, props.requisition);
watch(open, (now) => now && start(props.requisition));
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>{{ requisition ? 'Ubah draf permintaan' : 'Buat permintaan tenaga kerja' }}</DialogTitle>
                <DialogDescription>
                    Disimpan sebagai draf. Setelah diajukan, atasan Anda memutuskannya dan isinya tidak bisa diubah
                    lagi.
                </DialogDescription>
            </DialogHeader>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save(() => (open = false))">
                <FormField id="rq-title" v-slot="field" label="Judul" :error="errorOf('title')" required>
                    <Input
                        id="rq-title"
                        v-model="form.title"
                        maxlength="150"
                        autocomplete="off"
                        placeholder="Tambahan kasir cabang Bandung"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="rq-position"
                        v-slot="field"
                        label="Posisi"
                        :error="errorOf('position_title')"
                        required
                    >
                        <Input
                            id="rq-position"
                            v-model="form.position_title"
                            maxlength="150"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="rq-department" v-slot="field" label="Departemen" :error="errorOf('department_id')">
                        <OptionSelect
                            id="rq-department"
                            v-model="form.department_id"
                            class="w-full"
                            :options="[
                                { value: '', label: 'Tidak ditentukan' },
                                ...departments.map((one) => ({ value: String(one.id), label: one.name })),
                            ]"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="rq-headcount"
                        v-slot="field"
                        label="Jumlah orang"
                        :error="errorOf('headcount')"
                        required
                    >
                        <Input
                            id="rq-headcount"
                            v-model="form.headcount"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="rq-target"
                        v-slot="field"
                        label="Tanggal target"
                        :error="errorOf('target_date')"
                        required
                    >
                        <DatePicker
                            id="rq-target"
                            v-model="form.target_date"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="rq-min"
                        v-slot="field"
                        label="Gaji terendah (Rp)"
                        :hint="rupiahHint(form.salary_min) ?? 'Kotor per bulan, per orang.'"
                        :error="errorOf('salary_min')"
                        required
                    >
                        <Input
                            id="rq-min"
                            v-model="form.salary_min"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="rq-max"
                        v-slot="field"
                        label="Gaji tertinggi (Rp)"
                        :hint="rupiahHint(form.salary_max) ?? 'Batas anggaran per orang.'"
                        :error="errorOf('salary_max') ?? rangeProblem(form.salary_min, form.salary_max) ?? undefined"
                        required
                    >
                        <Input
                            id="rq-max"
                            v-model="form.salary_max"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField id="rq-reason" v-slot="field" label="Alasan" :error="errorOf('reason')" required>
                    <OptionSelect
                        id="rq-reason"
                        v-model="form.reason"
                        class="w-full"
                        :options="reasonChoices"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="rq-note"
                    v-slot="field"
                    label="Penjelasan"
                    :hint="form.reason === 'other' ? 'Wajib untuk alasan lainnya.' : 'Opsional.'"
                    :error="errorOf('reason_note')"
                >
                    <Textarea
                        id="rq-note"
                        v-model="form.reason_note"
                        maxlength="1000"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="open = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan draf
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
