<script setup lang="ts">
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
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
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { timeZone, zoneAbbreviation } from '@/shared/lib/format';
import { useRescheduleForm } from '../composables/usePipeline';
import type { Interview } from '../types/pipeline';

const props = defineProps<{ tenant: string; interview: Interview }>();
const emit = defineEmits<{ close: [] }>();

const { form, errorOf, refusal, start, save } = useRescheduleForm(props.tenant);
const zone = computed(() => `${zoneAbbreviation(new Date())} (${timeZone()})`);
start(props.interview);
</script>

<template>
    <Dialog :open="true" @update:open="(open) => !open && emit('close')">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Ubah jadwal wawancara</DialogTitle>
                <DialogDescription>
                    Pewawancara dan kriteria tetap. Pewawancara diberi tahu lewat lonceng; unduh ulang berkas .ics untuk
                    memperbarui kalender.
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save(interview.id, () => emit('close'))">
                <FormField id="rs-date" v-slot="field" label="Tanggal" :error="errorOf('date')" required>
                    <DatePicker
                        id="rs-date"
                        v-model="form.date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="rs-starts"
                        v-slot="field"
                        label="Jam mulai"
                        :hint="`Waktu ${zone}, contoh 09:00.`"
                        :error="errorOf('starts')"
                        required
                    >
                        <Input
                            id="rs-starts"
                            v-model="form.starts"
                            inputmode="numeric"
                            maxlength="5"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="rs-ends" v-slot="field" label="Jam selesai" :error="errorOf('ends')" required>
                        <Input
                            id="rs-ends"
                            v-model="form.ends"
                            inputmode="numeric"
                            maxlength="5"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField id="rs-place" v-slot="field" label="Tempat atau tautan" :error="errorOf('place')" required>
                    <Input
                        id="rs-place"
                        v-model="form.place"
                        maxlength="200"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="rs-note" v-slot="field" label="Catatan untuk pewawancara" :error="errorOf('note')">
                    <Textarea
                        id="rs-note"
                        v-model="form.note"
                        maxlength="1000"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="emit('close')">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan jadwal
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
