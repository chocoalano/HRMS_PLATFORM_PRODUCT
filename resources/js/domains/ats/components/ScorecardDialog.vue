<script setup lang="ts">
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
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { useScorecardForm } from '../composables/usePipeline';
import { scoreChoices } from '../schemas/pipeline';
import type { Interview } from '../types/pipeline';

/** The looker's own scores for one interview. Drawn anew for each, as its criteria differ. */
const props = defineProps<{ tenant: string; interview: Interview }>();
const emit = defineEmits<{ close: [] }>();

const { form, error, confirming, review, send } = useScorecardForm(
    props.tenant,
    () => props.interview.id,
    () => props.interview.criteria.length,
);
const options = [
    { value: '0', label: 'Pilih nilai' },
    ...scoreChoices.map((one) => ({ value: String(one.value), label: one.label })),
];
</script>

<template>
    <Dialog :open="true" @update:open="(open) => !open && $emit('close')">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Isi penilaian</DialogTitle>
                <DialogDescription>
                    Wawancara {{ interview.starts_at }}. Skor orang lain baru tampil setelah milik Anda terkirim.
                </DialogDescription>
            </DialogHeader>
            <form
                novalidate
                class="flex flex-col gap-4"
                @submit.prevent="confirming ? send(() => emit('close')) : review()"
            >
                <FormField
                    v-for="(criterion, index) in interview.criteria"
                    :id="`sc-${index}`"
                    :key="criterion.name"
                    :label="`${criterion.name} (bobot ${criterion.weight})`"
                    required
                >
                    <OptionSelect
                        :id="`sc-${index}`"
                        class="w-full"
                        :model-value="String(form.scores[index] ?? 0)"
                        :options="options"
                        :disabled="confirming"
                        @update:model-value="form.scores[index] = Number($event)"
                    />
                </FormField>
                <p v-if="error" role="alert" class="text-sm text-destructive">{{ error }}</p>
                <FormField id="sc-note" v-slot="field" label="Catatan" :error="form.errors.note">
                    <Textarea
                        id="sc-note"
                        v-model="form.note"
                        maxlength="2000"
                        :disabled="confirming"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <Notice v-if="confirming" tone="warning">
                    Penilaian tidak bisa diubah setelah dikirim. Periksa sekali lagi.
                </Notice>
                <DialogFooter>
                    <Button v-if="confirming" type="button" variant="outline" @click="confirming = false">
                        Ubah lagi
                    </Button>
                    <Button v-else type="button" variant="outline" @click="$emit('close')">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        {{ confirming ? 'Kirim penilaian' : 'Lanjutkan' }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
