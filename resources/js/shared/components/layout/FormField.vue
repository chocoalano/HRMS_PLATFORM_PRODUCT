<script setup lang="ts">
import { computed } from 'vue';

import { Label } from '@/shared/components/ui/label';

const props = defineProps<{
    /** The control's id, which the label points at. */
    id: string;
    label: string;
    error?: string;
    hint?: string;
    required?: boolean;
}>();

defineSlots<{
    default(props: { describedby: string | undefined; invalid: true | undefined }): unknown;
}>();

const describedby = computed(
    () =>
        [props.hint ? `${props.id}-hint` : null, props.error ? `${props.id}-error` : null]
            .filter((id) => id !== null)
            .join(' ') || undefined,
);
</script>

<template>
    <div class="flex flex-col gap-2">
        <Label :for="id">
            {{ label }}
            <span v-if="required" class="text-muted-foreground">(wajib)</span>
        </Label>
        <slot :describedby="describedby" :invalid="error ? true : undefined" />
        <p v-if="hint" :id="`${id}-hint`" class="text-sm text-muted-foreground">{{ hint }}</p>
        <p v-if="error" :id="`${id}-error`" class="text-sm text-destructive">{{ error }}</p>
    </div>
</template>
