<script setup lang="ts">
import { parseDate, type DateValue } from '@internationalized/date';
import { CalendarIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { Calendar } from '@/shared/components/ui/calendar';
import { Popover, PopoverContent, PopoverTrigger } from '@/shared/components/ui/popover';
import { formatDate } from '@/shared/lib/format';

/** A date as `YYYY-MM-DD`, or empty when none is chosen. */
const props = defineProps<{
    modelValue: string;
    id: string;
    name?: string;
    disabled?: boolean;
    ariaInvalid?: boolean;
    ariaDescribedby?: string;
}>();

const emit = defineEmits<{ 'update:modelValue': [value: string] }>();

const open = ref(false);
const chosen = computed(() => {
    try {
        return props.modelValue ? parseDate(props.modelValue) : undefined;
    } catch {
        return undefined;
    }
});

function choose(date: DateValue | undefined) {
    emit('update:modelValue', date?.toString() ?? '');
    open.value = false;
}
</script>

<template>
    <Popover v-model:open="open">
        <PopoverTrigger as-child>
            <Button
                :id="id"
                type="button"
                variant="outline"
                :name="name"
                :disabled="disabled"
                :aria-invalid="ariaInvalid || undefined"
                :aria-describedby="ariaDescribedby"
                class="w-full justify-start font-normal"
                :class="{ 'text-muted-foreground': !chosen }"
            >
                <CalendarIcon aria-hidden="true" />
                {{ chosen ? formatDate(modelValue) : 'Pilih tanggal' }}
            </Button>
        </PopoverTrigger>
        <PopoverContent class="w-auto p-0" align="start">
            <Calendar
                locale="id-ID"
                :week-starts-on="1"
                weekday-format="short"
                :model-value="chosen"
                :default-placeholder="chosen"
                prevent-deselect
                initial-focus
                @update:model-value="(date) => choose(date as DateValue | undefined)"
            />
            <div v-if="chosen" class="border-t p-2">
                <Button type="button" variant="ghost" size="sm" class="w-full" @click="choose(undefined)">
                    Kosongkan tanggal
                </Button>
            </div>
        </PopoverContent>
    </Popover>
</template>
