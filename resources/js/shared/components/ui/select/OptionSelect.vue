<script setup lang="ts">
import type { HTMLAttributes } from 'vue';
import { computed } from 'vue';

import Select from './Select.vue';
import SelectContent from './SelectContent.vue';
import SelectItem from './SelectItem.vue';
import SelectTrigger from './SelectTrigger.vue';
import SelectValue from './SelectValue.vue';

/** One choice from a short list. An option may have an empty value, such as "Semua". */
const props = defineProps<{
    modelValue: string;
    options: { value: string; label: string }[];
    id?: string;
    size?: 'sm' | 'default';
    disabled?: boolean;
    class?: HTMLAttributes['class'];
    ariaLabel?: string;
    ariaInvalid?: boolean;
    ariaDescribedby?: string;
}>();

const emit = defineEmits<{ 'update:modelValue': [value: string] }>();

// The list underneath refuses an empty value, which is what "nothing chosen" is to a form.
const EMPTY = '__empty__';
const inside = (value: string) => (value === '' ? EMPTY : value);
const label = computed(() => props.options.find((option) => option.value === props.modelValue)?.label);
</script>

<template>
    <Select
        :model-value="inside(modelValue)"
        :disabled="disabled"
        @update:model-value="(value) => emit('update:modelValue', value === EMPTY ? '' : String(value))"
    >
        <SelectTrigger
            :id="id"
            :size="size"
            :class="props.class"
            :aria-label="ariaLabel"
            :aria-invalid="ariaInvalid || undefined"
            :aria-describedby="ariaDescribedby"
        >
            <SelectValue>{{ label }}</SelectValue>
        </SelectTrigger>
        <SelectContent class="max-h-72">
            <SelectItem v-for="option in options" :key="option.value" :value="inside(option.value)">
                {{ option.label }}
            </SelectItem>
        </SelectContent>
    </Select>
</template>
