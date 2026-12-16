<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { approvalRoutes } from '../api/routes';
import { overdueChoicesFor, subjectLabels } from '../schemas/labels';
import type { Rule } from '../types';

/** How one kind of request is answered. */
const props = defineProps<{ tenant: string; rule: Rule }>();

const form = useForm({
    tenant: props.tenant,
    subject: props.rule.subject,
    levels: String(props.rule.levels),
    department_head: props.rule.department_head,
    hr: props.rule.hr,
    finance: props.rule.finance,
    hours: props.rule.hours === null ? '' : String(props.rule.hours),
    on_overdue: props.rule.on_overdue,
});

const levels = [
    { value: '1', label: '1 tingkat: atasan langsung' },
    { value: '2', label: '2 tingkat: lalu atasannya' },
];

const extras = [
    { key: 'department_head', label: 'Kepala departemen' },
    { key: 'hr', label: 'HR' },
    { key: 'finance', label: 'Finance' },
] as const;

function save() {
    form.transform((data) => ({
        ...data,
        levels: Number(data.levels),
        hours: data.hours === '' ? null : Number(data.hours),
    })).put(approvalRoutes.rules, { preserveScroll: true });
}
</script>

<template>
    <form novalidate class="flex flex-col gap-4" @submit.prevent="save">
        <div class="flex flex-wrap items-baseline justify-between gap-2">
            <h3 class="text-sm font-medium">{{ subjectLabels[rule.subject] }}</h3>
            <span v-if="rule.version" class="text-xs text-muted-foreground">Versi {{ rule.version }}</span>
        </div>
        <FormField :id="`levels-${rule.subject}`" label="Tingkat persetujuan" :error="form.errors.levels">
            <OptionSelect :id="`levels-${rule.subject}`" v-model="form.levels" class="w-full" :options="levels" />
        </FormField>
        <div role="group" :aria-labelledby="`extras-${rule.subject}`" class="flex flex-col gap-2">
            <p :id="`extras-${rule.subject}`" class="text-sm font-medium">Setelah atasan, minta juga</p>
            <div v-for="one in extras" :key="one.key" class="flex items-center gap-2">
                <Checkbox
                    :id="`${one.key}-${rule.subject}`"
                    :model-value="form[one.key]"
                    @update:model-value="form[one.key] = $event === true"
                />
                <Label :for="`${one.key}-${rule.subject}`" class="font-normal">{{ one.label }}</Label>
            </div>
            <p class="text-xs text-muted-foreground">
                Urutannya seperti di atas. Kepala departemen diatur di Struktur organisasi; Finance adalah pemegang izin
                kelola payroll.
            </p>
        </div>
        <FormField
            :id="`hours-${rule.subject}`"
            v-slot="field"
            label="Batas waktu per giliran (jam)"
            hint="Kosongkan bila tidak dibatasi. Pengingat dikirim di separuh waktu."
            :error="form.errors.hours"
        >
            <Input
                :id="`hours-${rule.subject}`"
                v-model="form.hours"
                type="number"
                inputmode="numeric"
                min="1"
                max="720"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
        <FormField :id="`overdue-${rule.subject}`" label="Saat lewat batas" :error="form.errors.on_overdue">
            <OptionSelect
                :id="`overdue-${rule.subject}`"
                v-model="form.on_overdue"
                class="w-full"
                :options="overdueChoicesFor(rule.subject)"
                :disabled="form.hours === ''"
            />
        </FormField>
        <Button
            type="submit"
            variant="outline"
            class="h-auto w-fit max-w-full whitespace-normal"
            :disabled="form.processing"
            :aria-busy="form.processing"
        >
            <Spinner v-if="form.processing" />
            Simpan aturan {{ subjectLabels[rule.subject] }}
        </Button>
    </form>
</template>
