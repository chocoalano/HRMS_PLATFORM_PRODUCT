<script setup lang="ts">
import { Button } from '@/shared/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import type { useMachines } from '../composables/useMachines';
import MachinePushFields from './MachinePushFields.vue';

defineProps<{ name: string; form: ReturnType<typeof useMachines>['settings'] }>();

const open = defineModel<boolean>('open', { required: true });
const emit = defineEmits<{ save: [] }>();
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto">
            <DialogHeader>
                <DialogTitle>Atur {{ name }}</DialogTitle>
                <DialogDescription>Cara mesin ini dikenali saat mengirim sendiri.</DialogDescription>
            </DialogHeader>
            <form id="machine-settings" novalidate @submit.prevent="emit('save')">
                <MachinePushFields
                    id="machine-settings"
                    v-model:serial="form.serial_number"
                    v-model:networks="form.allowed_networks"
                    v-model:reads-status="form.reads_status"
                    :errors="form.errors"
                />
            </form>
            <DialogFooter>
                <Button type="submit" form="machine-settings" :disabled="form.processing">
                    {{ form.processing ? 'Menyimpan…' : 'Simpan' }}
                </Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>
