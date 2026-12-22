<script setup lang="ts">
import { computed } from 'vue';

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
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import type { useCheckin } from '../composables/useGoals';
import { measureSentence, readAs } from '../schemas/performance';

const props = defineProps<{ checkin: ReturnType<typeof useCheckin> }>();

const { form, goal, open, errorOf, valuesError, save } = props.checkin;

const done = [
    { value: '', label: 'Tidak diubah' },
    { value: '1', label: 'Selesai' },
    { value: '0', label: 'Belum selesai' },
];
const rows = computed(() => (goal.value?.measures ?? []).map((measure, at) => ({ measure, value: form.values[at] })));
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Check-in</DialogTitle>
                <DialogDescription class="break-words">{{ goal?.title }}</DialogDescription>
            </DialogHeader>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <template v-for="(row, at) in rows" :key="row.measure.id">
                    <FormField
                        v-if="row.value"
                        :id="`checkin-${at}`"
                        v-slot="field"
                        :label="row.measure.title"
                        :hint="
                            [measureSentence(row.measure), readAs(row.value?.value ?? '')].filter(Boolean).join('. ')
                        "
                    >
                        <OptionSelect
                            v-if="row.measure.direction === 'binary'"
                            :id="`checkin-${at}`"
                            v-model="row.value.value"
                            class="w-full"
                            :options="done"
                            :aria-describedby="field.describedby"
                        />
                        <Input
                            v-else
                            :id="`checkin-${at}`"
                            v-model="row.value.value"
                            inputmode="decimal"
                            maxlength="22"
                            :placeholder="`Nilai sekarang${row.measure.unit ? ` (${row.measure.unit})` : ''}`"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </template>
                <p v-if="valuesError" class="text-sm text-destructive" role="alert">{{ valuesError }}</p>
                <FormField id="checkin-note" v-slot="field" label="Catatan" :error="errorOf('note')">
                    <Textarea
                        id="checkin-note"
                        v-model="form.note"
                        maxlength="1000"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="checkin-evidence"
                    v-slot="field"
                    label="Bukti"
                    hint="PDF, PNG, atau JPEG, paling besar 5 MB."
                    :error="errorOf('evidence')"
                >
                    <FilePicker
                        id="checkin-evidence"
                        v-model="form.evidence"
                        accept=".pdf,.png,.jpg,.jpeg"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="ghost" @click="open = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan check-in
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
