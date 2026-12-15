<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { employeeRoutes } from '../api/routes';
import { genderLabels, profileFieldLabels, proofFields, ptkpStatuses } from '../schemas/labels';
import type { ProfileField } from '../types';

const props = defineProps<{ tenant: string }>();

const form = useForm({
    tenant: props.tenant,
    full_name: '',
    birth_date: '',
    gender: '',
    nik: '',
    npwp: '',
    bpjs_health: '',
    bpjs_employment: '',
    ptkp_status: '',
    bank_name: '',
    bank_account: '',
    bank_holder: '',
    proof: null as File | null,
});

const unchanged = { value: '', label: 'Tidak diubah' };
const genders = [unchanged, ...Object.entries(genderLabels).map(([value, label]) => ({ value, label }))];
const statuses = [unchanged, ...ptkpStatuses.map((status) => ({ value: status, label: status }))];

type TextField = Exclude<ProfileField, 'birth_date' | 'gender' | 'ptkp_status'>;

const numbers: { field: TextField; hint?: string }[] = [
    { field: 'nik', hint: '16 angka sesuai KTP.' },
    { field: 'npwp', hint: '15 atau 16 angka, tanpa titik dan strip.' },
    { field: 'bpjs_health' },
    { field: 'bpjs_employment' },
];
const bank: { field: TextField; hint?: string }[] = [
    { field: 'bank_name' },
    { field: 'bank_account', hint: 'Angka saja, tanpa spasi.' },
    { field: 'bank_holder', hint: 'Sesuai buku tabungan.' },
];

const needsProof = computed(() => proofFields.some((field) => form[field] !== ''));
const refused = computed(() => (form.errors as Record<string, string | undefined>).change);

function submit() {
    // What is left empty stays as it is, so it is not sent at all.
    form.transform((data) =>
        Object.fromEntries(Object.entries(data).filter(([, value]) => value !== '' && value !== null)),
    ).post(employeeRoutes.ownProfileChanges, { preserveScroll: true, onSuccess: () => form.reset() });
}
</script>

<template>
    <form novalidate class="flex flex-col gap-5" @submit.prevent="submit">
        <p class="text-sm text-muted-foreground">
            Isi hanya yang ingin diubah. Data baru berlaku setelah disetujui HR.
        </p>
        <Notice v-if="refused" tone="danger">{{ refused }}</Notice>

        <div class="grid gap-5 sm:grid-cols-2">
            <FormField
                id="change-full_name"
                v-slot="field"
                :label="profileFieldLabels.full_name"
                :error="form.errors.full_name"
            >
                <Input
                    id="change-full_name"
                    v-model="form.full_name"
                    autocomplete="name"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
            <FormField
                id="change-birth_date"
                v-slot="field"
                :label="profileFieldLabels.birth_date"
                :error="form.errors.birth_date"
            >
                <DatePicker
                    id="change-birth_date"
                    v-model="form.birth_date"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
            <FormField id="change-gender" v-slot="field" :label="profileFieldLabels.gender" :error="form.errors.gender">
                <OptionSelect
                    id="change-gender"
                    v-model="form.gender"
                    class="w-full"
                    :options="genders"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
            <FormField
                id="change-ptkp_status"
                v-slot="field"
                :label="profileFieldLabels.ptkp_status"
                :error="form.errors.ptkp_status"
            >
                <OptionSelect
                    id="change-ptkp_status"
                    v-model="form.ptkp_status"
                    class="w-full"
                    :options="statuses"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
            <FormField
                v-for="entry in [...numbers, ...bank]"
                :id="`change-${entry.field}`"
                :key="entry.field"
                v-slot="field"
                :label="profileFieldLabels[entry.field]"
                :hint="entry.hint"
                :error="form.errors[entry.field]"
            >
                <Input
                    :id="`change-${entry.field}`"
                    v-model="form[entry.field]"
                    autocomplete="off"
                    :inputmode="entry.field === 'bank_name' || entry.field === 'bank_holder' ? 'text' : 'numeric'"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
        </div>

        <FormField
            id="change-proof"
            v-slot="field"
            label="Bukti"
            :required="needsProof"
            hint="PDF, JPG, atau PNG, paling besar 5 MB. Wajib untuk nama, NIK, NPWP, PTKP, dan rekening."
            :error="form.errors.proof"
        >
            <FilePicker
                id="change-proof"
                v-model="form.proof"
                accept=".pdf,.jpg,.jpeg,.png"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>

        <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
            <Spinner v-if="form.processing" />
            {{ form.processing ? 'Mengirim…' : 'Kirim ke HR' }}
        </Button>
    </form>
</template>
