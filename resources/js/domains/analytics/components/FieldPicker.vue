<script setup lang="ts">
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Label } from '@/shared/components/ui/label';
import { fieldLabel } from '../schemas/labels';
import type { OfferedField } from '../types';
import ClassificationBadge from './ClassificationBadge.vue';

/** The fields of a dataset to choose from, each with how sensitive it is. Nothing else is listed. */
defineProps<{ fields: OfferedField[]; idPrefix: string }>();

const selected = defineModel<string[]>({ required: true });

function toggle(name: string, on: boolean) {
    selected.value = on ? [...selected.value, name] : selected.value.filter((chosen) => chosen !== name);
}
</script>

<template>
    <ul class="grid gap-x-6 gap-y-2 sm:grid-cols-2">
        <li v-for="field in fields" :key="field.name" class="flex items-center gap-2">
            <Checkbox
                :id="`${idPrefix}-${field.name}`"
                :model-value="selected.includes(field.name)"
                @update:model-value="(on) => toggle(field.name, on === true)"
            />
            <Label
                :for="`${idPrefix}-${field.name}`"
                class="flex flex-1 items-center justify-between gap-2 font-normal"
            >
                {{ fieldLabel(field.name) }}
                <ClassificationBadge :value="field.class" />
            </Label>
        </li>
    </ul>
</template>
