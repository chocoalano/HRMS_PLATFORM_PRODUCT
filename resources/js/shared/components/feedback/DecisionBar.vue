<script setup lang="ts">
import { CheckIcon, XIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { formatRupiah } from '@/shared/lib/format';

/**
 * A note and the two answers, under one request. For a request about a sum, `adjustable` is the most
 * the approver may agree to, and an amount may be given to agree to less.
 */
defineProps<{ id: string; busy: boolean; placeholder?: string; adjustable?: number | null; error?: string }>();
const note = defineModel<string>('note', { default: '' });
const amount = defineModel<string>('amount', { default: '' });
defineEmits<{ decide: [approved: boolean] }>();
</script>

<template>
    <div class="flex flex-wrap items-center gap-2">
        <!-- The note takes a row of its own, so that what it asks for is read whole whatever the width. -->
        <Input
            :id="id"
            v-model="note"
            class="basis-full"
            maxlength="300"
            autocomplete="off"
            :aria-label="placeholder ?? 'Catatan untuk karyawan (opsional)'"
            :aria-invalid="error ? true : undefined"
            :placeholder="placeholder ?? 'Catatan (opsional)'"
        />
        <Input
            v-if="adjustable"
            :id="`${id}-amount`"
            v-model="amount"
            class="w-56"
            inputmode="numeric"
            autocomplete="off"
            aria-label="Jumlah yang disetujui (Rp)"
            :placeholder="`Jumlah (maks ${formatRupiah(adjustable)})`"
        />
        <Button size="sm" :disabled="busy" @click="$emit('decide', true)">
            <CheckIcon aria-hidden="true" />
            Setujui
        </Button>
        <Button size="sm" variant="outline" :disabled="busy" @click="$emit('decide', false)">
            <XIcon aria-hidden="true" />
            Tolak
        </Button>
        <Notice v-if="error" tone="danger" class="basis-full">{{ error }}</Notice>
    </div>
</template>
