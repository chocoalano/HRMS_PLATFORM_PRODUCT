<script setup lang="ts">
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Textarea } from '@/shared/components/ui/textarea';

/** The word before a candidate is rejected, or recorded as having left. */
const props = defineProps<{
    asking: { kind: 'reject' | 'withdraw'; of: { name: string } } | null;
    error?: string;
    processing: boolean;
}>();

const reason = defineModel<string>('reason', { required: true });

defineEmits<{ confirm: []; close: [] }>();

const rejecting = computed(() => props.asking?.kind === 'reject');
const title = computed(() => (rejecting.value ? 'Tolak kandidat?' : 'Catat mundur?'));
const description = computed(() =>
    rejecting.value
        ? `${props.asking?.of.name} dipindahkan ke tahap ditolak. Alasannya hanya terlihat oleh tim rekrutmen.`
        : `${props.asking?.of.name} tidak lagi mengikuti proses ini.`,
);
</script>

<template>
    <ConfirmDialog
        :open="asking !== null"
        :title="title"
        :description="description"
        :confirm-label="rejecting ? 'Tolak' : 'Catat mundur'"
        :destructive="rejecting"
        :processing="processing"
        @update:open="(open) => !open && $emit('close')"
        @confirm="$emit('confirm')"
    >
        <FormField id="pl-reason" v-slot="field" label="Alasan" :error="error" :required="rejecting">
            <Textarea
                id="pl-reason"
                v-model="reason"
                maxlength="500"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
    </ConfirmDialog>
</template>
