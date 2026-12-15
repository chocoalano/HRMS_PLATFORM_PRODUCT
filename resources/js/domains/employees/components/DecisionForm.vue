<script setup lang="ts">
import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';

defineProps<{
    id: string;
    /** The reader asked for it. */
    mine: boolean;
    note: string;
    processing: boolean;
    error?: string;
}>();

const emit = defineEmits<{
    'update:note': [value: string];
    decide: [choice: 'approve' | 'reject'];
}>();
</script>

<template>
    <p v-if="mine" class="text-sm text-muted-foreground">
        Ini pengajuan Anda. Orang lain yang berhak harus memutuskannya.
    </p>
    <div v-else class="flex flex-col gap-2">
        <Notice v-if="error" tone="danger">{{ error }}</Notice>
        <Label :for="id">Catatan keputusan (opsional)</Label>
        <Input
            :id="id"
            :model-value="note"
            autocomplete="off"
            @update:model-value="(value) => emit('update:note', String(value))"
        />
        <div class="flex flex-wrap gap-2">
            <Button size="sm" :disabled="processing" @click="emit('decide', 'approve')">Setujui</Button>
            <Button size="sm" variant="outline" :disabled="processing" @click="emit('decide', 'reject')">Tolak</Button>
        </div>
    </div>
</template>
