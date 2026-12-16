<script setup lang="ts">
import { computed, ref, watch } from 'vue';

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
import { useApply } from '../composables/usePipeline';
import { openingLabel } from '../schemas/pipeline';
import type { Opening } from '../types/pipeline';

/** Putting one candidate forward for an opening. */
const props = defineProps<{
    tenant: string;
    candidate: { id: number; name: string } | null;
    openings: Opening[];
}>();

const emit = defineEmits<{ close: [] }>();

const { form, refusal, apply } = useApply(props.tenant);
const chosen = ref('');
const problem = ref('');
const options = computed(() => [
    { value: '', label: 'Pilih lowongan' },
    ...props.openings.map((one) => ({ value: String(one.id), label: openingLabel(one) })),
]);

watch(
    () => props.candidate?.id,
    () => {
        chosen.value = '';
        problem.value = '';
        form.clearErrors();
    },
);

function send() {
    problem.value = chosen.value ? '' : 'Pilih lowongannya.';
    if (problem.value || !props.candidate) return;
    apply(Number(chosen.value), props.candidate.id, () => emit('close'));
}
</script>

<template>
    <Dialog :open="candidate !== null" @update:open="(open) => !open && $emit('close')">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Lamarkan ke lowongan</DialogTitle>
                <DialogDescription>{{ candidate?.name }} masuk ke tahap pertama lowongan itu.</DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <p v-if="!openings.length" class="text-sm text-muted-foreground">
                Tidak ada lowongan terbuka yang belum ia ikuti.
            </p>
            <form v-else novalidate class="flex flex-col gap-4" @submit.prevent="send">
                <FormField id="ap-opening" v-slot="field" label="Lowongan" :error="problem" required>
                    <OptionSelect
                        id="ap-opening"
                        v-model="chosen"
                        class="w-full"
                        :options="options"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="$emit('close')">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Lamarkan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
