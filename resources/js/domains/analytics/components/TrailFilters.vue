<script setup lang="ts">
import { computed, watch } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { useTrail } from '../composables/useTrail';
import type { ActionOption, Option, TrailFilters } from '../types';

/** What narrows the trail: who, what, about what, when, and together with which others. */
const props = defineProps<{
    filters: TrailFilters;
    categories: Option[];
    actions: ActionOption[];
    /** The page is being asked for again. */
    busy?: boolean;
}>();

const { filters: form, active, apply, reset } = useTrail(props.filters);

const categoryOptions = computed(() => [{ value: '', label: 'Semua kategori' }, ...props.categories]);
/** The actions of the chosen category only, so that the list stays short enough to choose from. */
const actionOptions = computed(() => [
    { value: '', label: 'Semua aksi' },
    ...props.actions
        .filter((action) => form.category === '' || action.category === form.category)
        .map(({ value, label }) => ({ value, label })),
]);

watch(
    () => form.category,
    () => {
        if (form.action !== '' && !actionOptions.value.some((option) => option.value === form.action)) {
            form.action = '';
        }
    },
);
</script>

<template>
    <form class="flex flex-col gap-4" data-tour="saring" @submit.prevent="apply">
        <div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
            <FormField id="trail-category" label="Kategori">
                <OptionSelect id="trail-category" v-model="form.category" :options="categoryOptions" />
            </FormField>
            <FormField id="trail-action" label="Aksi">
                <OptionSelect id="trail-action" v-model="form.action" :options="actionOptions" />
            </FormField>
            <FormField
                id="trail-actor"
                v-slot="field"
                label="Pelaku (ID akun)"
                hint="Klik nama pelaku di tabel untuk menyaring tanpa mengetik."
            >
                <Input id="trail-actor" v-model="form.actor" :aria-describedby="field.describedby" />
            </FormField>
            <FormField id="trail-object" v-slot="field" label="Objek" hint="Jenis dan nomor, misalnya employee:7.">
                <Input id="trail-object" v-model="form.object" :aria-describedby="field.describedby" />
            </FormField>
            <FormField id="trail-from" label="Dari tanggal">
                <DatePicker id="trail-from" v-model="form.from" />
            </FormField>
            <FormField id="trail-until" label="Sampai tanggal">
                <DatePicker id="trail-until" v-model="form.until" />
            </FormField>
            <FormField id="trail-correlation" v-slot="field" label="ID korelasi">
                <Input id="trail-correlation" v-model="form.correlation_id" :aria-describedby="field.describedby" />
            </FormField>
        </div>
        <div class="flex flex-wrap gap-2">
            <Button type="submit" :disabled="busy" :aria-busy="busy">
                <Spinner v-if="busy" />
                Terapkan
            </Button>
            <Button v-if="active" type="button" variant="outline" @click="reset">Atur ulang</Button>
        </div>
    </form>
</template>
