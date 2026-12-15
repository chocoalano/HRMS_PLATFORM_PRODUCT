<script setup lang="ts">
import { CheckIcon, XIcon } from '@lucide/vue';

import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';

/** A note and the two answers, under one request. */
defineProps<{ id: string; busy: boolean; placeholder?: string }>();
const note = defineModel<string>('note', { default: '' });
defineEmits<{ decide: [approved: boolean] }>();
</script>

<template>
    <div class="flex flex-wrap items-center gap-2">
        <Input
            :id="id"
            v-model="note"
            class="min-w-48 flex-1"
            maxlength="300"
            autocomplete="off"
            :aria-label="placeholder ?? 'Catatan untuk karyawan (opsional)'"
            :placeholder="placeholder ?? 'Catatan (opsional)'"
        />
        <Button size="sm" :disabled="busy" @click="$emit('decide', true)">
            <CheckIcon aria-hidden="true" />
            Setujui
        </Button>
        <Button size="sm" variant="outline" :disabled="busy" @click="$emit('decide', false)">
            <XIcon aria-hidden="true" />
            Tolak
        </Button>
    </div>
</template>
