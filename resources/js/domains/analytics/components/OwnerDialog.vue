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
import { useOwner } from '../composables/useCatalog';
import type { CatalogRow, OwnerChoice } from '../types';

/** Who answers for a metric: someone who holds an analytics permission here. */
const props = defineProps<{
    tenant: string;
    metric: CatalogRow;
    owners: OwnerChoice[];
    errors?: Record<string, string | undefined>;
}>();

const open = defineModel<boolean>('open', { default: false });

const current = computed(() => props.owners.find((owner) => owner.label === props.metric.owner)?.value ?? '');
const { form, problem, assign } = useOwner(props.tenant, props.metric.key, current.value);
const error = computed(() => problem.value ?? form.errors.owner ?? props.errors?.owner);
const options = computed(() => [{ value: '', label: 'Pilih orang' }, ...props.owners]);
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="sm:max-w-md">
            <DialogHeader>
                <DialogTitle>Pemilik {{ metric.name }}</DialogTitle>
                <DialogDescription>
                    Pemilik menjawab bila angka ini dipertanyakan. Ia tidak boleh mensertifikasi metriknya sendiri.
                </DialogDescription>
            </DialogHeader>
            <form class="flex flex-col gap-4" @submit.prevent="assign(() => (open = false))">
                <FormField id="owner-choice" label="Pemilik" required :error="error">
                    <OptionSelect id="owner-choice" v-model="form.owner" :options="options" />
                </FormField>
                <DialogFooter>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan pemilik
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
