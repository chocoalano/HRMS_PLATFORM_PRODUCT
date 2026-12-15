<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { PencilLineIcon } from '@lucide/vue';
import { computed, ref, watch } from 'vue';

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
    DialogTrigger,
} from '@/shared/components/ui/dialog';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { attendanceRoutes } from '../api/routes';
import type { ShiftChoice } from '../types';

const props = defineProps<{ tenant: string; date: string; shifts: ShiftChoice[] }>();

const open = ref(false);
const form = useForm({
    tenant: props.tenant,
    work_date: props.date,
    entry_id: '',
    clock_in: '',
    clock_out: '',
    reason: '',
    evidence: null as File | null,
});

const choices = computed(() => props.shifts.filter((one) => one.date === form.work_date));
const shiftOptions = computed(() => [
    { value: '', label: 'Pilih shift' },
    ...choices.value.map((one) => ({ value: one.id.toString(), label: one.label })),
]);
watch(
    () => form.work_date,
    () => {
        form.entry_id = '';
    },
);

function send() {
    form.post(attendanceRoutes.corrections, {
        preserveScroll: true,
        onSuccess: () => {
            form.reset();
            open.value = false;
        },
    });
}
</script>

<template>
    <Dialog v-model:open="open">
        <DialogTrigger as-child>
            <Button variant="outline" size="sm">
                <PencilLineIcon aria-hidden="true" />
                Ajukan koreksi
            </Button>
        </DialogTrigger>
        <DialogContent class="max-h-[90dvh] overflow-y-auto">
            <DialogHeader>
                <DialogTitle>Koreksi absensi</DialogTitle>
                <DialogDescription>
                    Isi jam yang sebenarnya. Absen asli tetap tersimpan; atasan atau HR yang memutuskan.
                </DialogDescription>
            </DialogHeader>
            <form id="correction-form" novalidate class="flex flex-col gap-4" @submit.prevent="send">
                <FormField id="correction-date" v-slot="field" label="Tanggal" :error="form.errors.work_date" required>
                    <DatePicker
                        id="correction-date"
                        v-model="form.work_date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    v-if="choices.length > 1"
                    id="correction-shift"
                    v-slot="field"
                    label="Shift"
                    hint="Hari itu punya lebih dari satu shift."
                    :error="(form.errors as Record<string, string | undefined>).entry_id"
                    required
                >
                    <OptionSelect
                        id="correction-shift"
                        v-model="form.entry_id"
                        class="w-full"
                        :options="shiftOptions"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="correction-in"
                        v-slot="field"
                        label="Jam masuk"
                        hint="JJ:MM. Kosongkan bila sudah benar."
                        :error="form.errors.clock_in"
                    >
                        <Input
                            id="correction-in"
                            v-model="form.clock_in"
                            inputmode="numeric"
                            placeholder="08:00"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="correction-out"
                        v-slot="field"
                        label="Jam pulang"
                        hint="JJ:MM. Kosongkan bila sudah benar."
                        :error="form.errors.clock_out"
                    >
                        <Input
                            id="correction-out"
                            v-model="form.clock_out"
                            inputmode="numeric"
                            placeholder="17:00"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField id="correction-reason" v-slot="field" label="Alasan" :error="form.errors.reason" required>
                    <Textarea
                        id="correction-reason"
                        v-model="form.reason"
                        maxlength="500"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="correction-evidence"
                    v-slot="field"
                    label="Bukti (opsional)"
                    hint="PDF, JPG, atau PNG, paling besar 5 MB."
                    :error="form.errors.evidence"
                >
                    <FilePicker
                        id="correction-evidence"
                        v-model="form.evidence"
                        accept=".pdf,.jpg,.jpeg,.png"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </form>
            <DialogFooter>
                <Button type="submit" form="correction-form" :disabled="form.processing">
                    {{ form.processing ? 'Mengirim…' : 'Ajukan' }}
                </Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>
