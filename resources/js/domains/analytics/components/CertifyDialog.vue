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
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { useCertification } from '../composables/useCatalog';
import { needsNote } from '../schemas/dashboard';
import type { CatalogRow } from '../types';

/**
 * Certifying says that the figure, at this version of its formula, is the one the company stands behind.
 * A new version of the formula starts again. Money and the law say what they were checked against.
 */
const props = defineProps<{ tenant: string; metric: CatalogRow; errors?: Record<string, string | undefined> }>();

const open = defineModel<boolean>('open', { default: false });

const { form, problem, certify } = useCertification(props.tenant, props.metric.key, props.metric.class);
const noteError = computed(() => problem.value ?? form.errors.validation_note ?? props.errors?.validation_note);
const ownerError = computed(() => props.errors?.owner);
const required = computed(() => needsNote(props.metric.class));
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90svh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Sertifikasi {{ metric.name }}</DialogTitle>
                <DialogDescription>
                    Berlaku untuk versi {{ metric.version }} dari rumusnya. Bila rumus berubah, metrik ini kembali
                    menjadi draf sampai disertifikasi ulang. Pemilik dan yang mensertifikasi harus orang berbeda.
                </DialogDescription>
            </DialogHeader>
            <form class="flex flex-col gap-4" @submit.prevent="certify(() => (open = false))">
                <p v-if="ownerError" class="text-sm text-destructive" role="alert">{{ ownerError }}</p>
                <FormField
                    id="certify-note"
                    v-slot="field"
                    label="Catatan validasi"
                    :required="required"
                    :error="noteError"
                    :hint="
                        required
                            ? 'Angka ini dicocokkan dengan apa, misalnya laporan pembukuan bulan tertentu. Wajib untuk metrik payroll dan legal.'
                            : 'Boleh dikosongkan. Paling banyak 500 karakter.'
                    "
                >
                    <Textarea
                        id="certify-note"
                        v-model="form.validation_note"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Sertifikasi versi {{ metric.version }}
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
