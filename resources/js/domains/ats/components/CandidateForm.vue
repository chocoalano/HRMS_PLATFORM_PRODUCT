<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { watch } from 'vue';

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
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { candidateRoutes } from '../api/candidates';
import { useCandidateForm } from '../composables/useCandidates';
import { consentMethodChoices, sourceChoices } from '../schemas/labels';
import type { CandidateDetail, ConsentText } from '../types/candidate';

const props = defineProps<{
    tenant: string;
    /** The company's date, which neither a birth date nor a consent may follow. */
    today: string;
    consent: ConsentText;
    /** The record being corrected; none for a new candidate. */
    candidate?: CandidateDetail;
}>();
const open = defineModel<boolean>('open', { default: false });

const { form, errorOf, duplicate, start, save } = useCandidateForm(props.tenant, props.today, props.candidate);
watch(open, (now) => now && start(props.candidate));
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>{{ candidate ? 'Ubah data kandidat' : 'Tambah kandidat' }}</DialogTitle>
                <DialogDescription>
                    Isi email atau nomor telepon, atau keduanya. Keduanya disimpan terenkripsi.
                </DialogDescription>
            </DialogHeader>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save(() => (open = false))">
                <FormField id="cd-name" v-slot="field" label="Nama lengkap" :error="errorOf('full_name')" required>
                    <Input
                        id="cd-name"
                        v-model="form.full_name"
                        maxlength="150"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField id="cd-email" v-slot="field" label="Email" :error="errorOf('email')">
                        <Input
                            id="cd-email"
                            v-model="form.email"
                            type="email"
                            maxlength="254"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="cd-phone"
                        v-slot="field"
                        label="Nomor telepon"
                        hint="0812… dan +62812… dianggap sama."
                        :error="errorOf('phone')"
                    >
                        <Input
                            id="cd-phone"
                            v-model="form.phone"
                            inputmode="tel"
                            maxlength="30"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cd-birth" v-slot="field" label="Tanggal lahir" :error="errorOf('birth_date')">
                        <DatePicker
                            id="cd-birth"
                            v-model="form.birth_date"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cd-source" v-slot="field" label="Sumber" :error="errorOf('source')" required>
                        <OptionSelect
                            id="cd-source"
                            v-model="form.source"
                            class="w-full"
                            :options="sourceChoices"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField
                    id="cd-note"
                    v-slot="field"
                    label="Catatan sumber"
                    hint="Opsional, misalnya nama pemberi rekomendasi atau iklan yang dilihat."
                    :error="errorOf('source_note')"
                >
                    <Textarea
                        id="cd-note"
                        v-model="form.source_note"
                        maxlength="300"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>

                <div
                    v-if="!candidate"
                    role="group"
                    aria-labelledby="cd-consent"
                    class="flex flex-col gap-4 rounded-lg border p-3"
                >
                    <p id="cd-consent" class="text-sm font-medium">Persetujuan pemakaian data</p>
                    <p class="text-sm break-words text-muted-foreground">
                        Pastikan kandidat menyetujui kalimat ini: “{{ consent.text }}”
                    </p>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="cd-method"
                            v-slot="field"
                            label="Cara diperoleh"
                            :error="errorOf('method')"
                            required
                        >
                            <OptionSelect
                                id="cd-method"
                                v-model="form.method"
                                class="w-full"
                                :options="[{ value: '', label: 'Pilih cara' }, ...consentMethodChoices]"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="cd-obtained"
                            v-slot="field"
                            label="Tanggal persetujuan"
                            :error="errorOf('obtained_on')"
                            required
                        >
                            <DatePicker
                                id="cd-obtained"
                                v-model="form.obtained_on"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField
                        id="cd-evidence"
                        v-slot="field"
                        label="Bukti persetujuan"
                        :hint="
                            form.method === 'uploaded_form'
                                ? 'Formulir yang ditandatangani: PDF, PNG, atau JPG, paling besar 5 MB.'
                                : 'Opsional: PDF, PNG, atau JPG, paling besar 5 MB.'
                        "
                        :error="errorOf('evidence')"
                        :required="form.method === 'uploaded_form'"
                    >
                        <FilePicker
                            id="cd-evidence"
                            v-model="form.evidence"
                            accept=".pdf,.png,.jpg,.jpeg"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>

                <Notice v-if="duplicate()" tone="warning">
                    <p>{{ duplicate()?.message }}</p>
                    <Button as-child variant="link" class="h-auto px-0">
                        <Link :href="candidateRoutes.candidate(duplicate()!.id)">Buka catatan yang sudah ada</Link>
                    </Button>
                    <div class="mt-2 flex items-start gap-2">
                        <Checkbox id="cd-anyway" v-model="form.allow_duplicate" />
                        <Label for="cd-anyway" class="leading-snug font-normal">
                            Tetap simpan sebagai catatan terpisah. Catatan ganda bisa digabungkan dari halaman kandidat.
                        </Label>
                    </div>
                </Notice>

                <DialogFooter>
                    <Button type="button" variant="outline" @click="open = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        {{ candidate ? 'Simpan' : 'Simpan kandidat' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
