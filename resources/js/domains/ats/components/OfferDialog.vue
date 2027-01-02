<script setup lang="ts">
import { computed, watch } from 'vue';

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
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { useOfferForm } from '../composables/useOffers';
import { makesVersion, salaryHint } from '../schemas/offer';
import type { Offer, OfferPanel } from '../types/offer';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

const props = defineProps<{
    tenant: string;
    application: number;
    candidate: string;
    position: string;
    panel: OfferPanel;
    /** The version being changed; none for a new offer. */
    offer?: Offer;
}>();
const open = defineModel<boolean>('open', { default: false });

const { form, errorOf, refusal, start, save } = useOfferForm(
    props.tenant,
    () => props.application,
    () => props.panel,
);
const templates = computed(() => props.panel.templates.map((one) => ({ value: String(one.id), label: one.name })));
const versions = computed(() => props.offer && makesVersion(props.offer));

watch(open, (now) => now && start(props.position, props.offer));
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>{{ offer ? 'Ubah offer' : 'Buat offer' }}</DialogTitle>
                <DialogDescription>
                    <template v-if="versions">
                        {{ candidate }}. Menyimpan perubahan membuat versi baru; versi {{ offer?.version }} ditarik dan
                        tetap tercatat.
                    </template>
                    <template v-else>
                        {{ candidate }}. Disimpan sebagai draf. {{ appName }} tidak mengirim apa pun ke kandidat.
                    </template>
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <Notice v-if="!templates.length" tone="warning">
                Belum ada templat surat. Minta HR menambahkannya di Templat dokumen.
            </Notice>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save(() => (open = false))">
                <FormField
                    id="of-template"
                    v-slot="field"
                    label="Templat surat"
                    hint="Isian yang tersedia: nama lengkap, jabatan, gaji, tanggal mulai, batas jawaban."
                    :error="errorOf('template_id')"
                    required
                >
                    <OptionSelect
                        id="of-template"
                        v-model="form.template_id"
                        class="w-full"
                        :options="templates"
                        :disabled="!templates.length"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="of-title" v-slot="field" label="Jabatan" :error="errorOf('job_title')" required>
                    <Input
                        id="of-title"
                        v-model="form.job_title"
                        maxlength="150"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="of-salary"
                    v-slot="field"
                    label="Gaji per bulan (Rp)"
                    :hint="salaryHint(form.salary, panel.salary_min, panel.salary_max)"
                    :error="errorOf('salary')"
                    required
                >
                    <Input
                        id="of-salary"
                        v-model="form.salary"
                        inputmode="numeric"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="of-start"
                        v-slot="field"
                        label="Mulai bekerja"
                        :error="errorOf('start_date')"
                        required
                    >
                        <DatePicker
                            id="of-start"
                            v-model="form.start_date"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="of-expires"
                        v-slot="field"
                        label="Batas jawaban"
                        hint="Hari terakhir kandidat bisa menerima."
                        :error="errorOf('expires_on')"
                        required
                    >
                        <DatePicker
                            id="of-expires"
                            v-model="form.expires_on"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="open = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing || !templates.length" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        {{ versions ? 'Simpan versi baru' : 'Simpan draf' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
