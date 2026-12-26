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
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDateTime } from '@/shared/lib/format';
import { useCorrection } from '../composables/useGovernance';
import { correctionKindHints, correctionKindLabels } from '../schemas/labels';
import type { CorrectionKind, TrailEntry } from '../types';

/**
 * A correction is a note beside a row; the row is never changed. The reason is the point of the note, so
 * it is asked for and cannot be left out.
 */
const props = defineProps<{
    tenant: string;
    entry: TrailEntry | null;
    errors?: Record<string, string | undefined>;
}>();

const open = defineModel<boolean>('open', { default: false });

const { form, problems, correct } = useCorrection(props.tenant);
const reasonError = computed(() => problems.value.reason ?? form.errors.reason ?? props.errors?.reason);
const kindError = computed(() => form.errors.kind ?? props.errors?.kind);

function submit() {
    if (props.entry) {
        correct(props.entry.id, () => {
            open.value = false;
        });
    }
}

const kinds = computed(() =>
    (Object.keys(correctionKindLabels) as CorrectionKind[]).map((value) => ({
        value,
        label: correctionKindLabels[value],
    })),
);
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90svh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Tulis catatan koreksi</DialogTitle>
                <DialogDescription>
                    Baris asli tidak diubah dan tidak dihapus. Koreksi ditulis sebagai catatan di sampingnya, dan
                    keduanya tampil bersama.
                </DialogDescription>
            </DialogHeader>

            <form v-if="entry" class="flex flex-col gap-4" @submit.prevent="submit">
                <p class="rounded-md border bg-muted/40 p-3 text-sm">
                    <span class="font-medium">{{ entry.label ?? entry.action }}</span>
                    <span class="block text-xs text-muted-foreground">{{ formatDateTime(entry.at) }}</span>
                </p>
                <FormField
                    id="correction-kind"
                    label="Jenis catatan"
                    :error="kindError"
                    :hint="correctionKindHints[form.kind as CorrectionKind]"
                >
                    <OptionSelect id="correction-kind" v-model="form.kind" :options="kinds" />
                </FormField>
                <FormField
                    id="correction-reason"
                    v-slot="field"
                    label="Alasan"
                    required
                    :error="reasonError"
                    hint="Apa yang keliru atau kurang, dan apa yang benar. Paling banyak 500 karakter."
                >
                    <Textarea
                        id="correction-reason"
                        v-model="form.reason"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan catatan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
