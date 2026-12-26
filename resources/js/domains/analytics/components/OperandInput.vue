<script setup lang="ts">
import { computed } from 'vue';

import { DatePicker } from '@/shared/components/ui/date-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { operandOf, typedOperand } from '../schemas/report';
import type { FieldKind, Operand } from '../types';

/** One value of a filter, drawn as the kind of the field says: a day, a number, yes or no, or words. */
const props = defineProps<{ kind: FieldKind; id: string; label: string }>();

const operand = defineModel<Operand | undefined>({ required: true });

const typed = computed(() => typedOperand(operand.value));
const set = (text: string) => {
    operand.value = operandOf(props.kind, text) ?? operand.value;
};
</script>

<template>
    <OptionSelect
        v-if="kind === 'bool'"
        :id="id"
        :aria-label="label"
        :model-value="typed || 'true'"
        :options="[
            { value: 'true', label: 'Ya' },
            { value: 'false', label: 'Tidak' },
        ]"
        @update:model-value="set"
    />
    <DatePicker v-else-if="kind === 'date'" :id="id" :model-value="typed" @update:model-value="set" />
    <Input
        v-else
        :id="id"
        :aria-label="label"
        :type="kind === 'text' ? 'text' : 'number'"
        :model-value="typed"
        :inputmode="kind === 'text' ? undefined : 'numeric'"
        @update:model-value="(value) => set(String(value))"
    />
</template>
