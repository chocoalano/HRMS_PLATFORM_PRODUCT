<script setup lang="ts">
import { PaperclipIcon } from '@lucide/vue';
import { useTemplateRef, watch } from 'vue';

import { Button } from '@/shared/components/ui/button';

/** Choosing one file. Only a browser's own file input may open the chooser, so one sits out of sight. */
const props = defineProps<{
    modelValue: File | null;
    id: string;
    accept?: string;
    disabled?: boolean;
    ariaInvalid?: boolean;
    ariaDescribedby?: string;
}>();

const emit = defineEmits<{ 'update:modelValue': [file: File | null] }>();

const input = useTemplateRef<HTMLInputElement>('input');

// The same file can be chosen again after the form has been cleared.
watch(
    () => props.modelValue,
    (file) => {
        if (!file && input.value) {
            input.value.value = '';
        }
    },
);
</script>

<template>
    <div class="flex min-w-0 flex-wrap items-center gap-3">
        <Button
            :id="id"
            type="button"
            variant="outline"
            :disabled="disabled"
            :aria-invalid="ariaInvalid || undefined"
            :aria-describedby="ariaDescribedby"
            @click="input?.click()"
        >
            <PaperclipIcon aria-hidden="true" />
            {{ modelValue ? 'Ganti file' : 'Pilih file' }}
        </Button>
        <span class="min-w-0 truncate text-sm" :class="{ 'text-muted-foreground': !modelValue }" role="status">
            {{ modelValue?.name ?? 'Belum ada file dipilih' }}
        </span>
        <input
            ref="input"
            type="file"
            class="hidden"
            tabindex="-1"
            aria-hidden="true"
            :accept="accept"
            :disabled="disabled"
            @change="emit('update:modelValue', ($event.target as HTMLInputElement).files?.[0] ?? null)"
        />
    </div>
</template>
