<script setup lang="ts">
import { computed, watch } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Alert, AlertDescription } from '@/shared/components/ui/alert';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Textarea } from '@/shared/components/ui/textarea';
import { useException } from '../composables/usePayroll';
import { exceptionLabels, exceptionRefusal, rupiah } from '../schemas/labels';
import type { PeriodException } from '../types';

const props = defineProps<{
    tenant: string;
    exceptions: PeriodException[];
    canSolve: boolean;
    fixed: boolean;
}>();

const { form, deciding, decide } = useException(props.tenant);

const asking = computed(() => deciding.value?.decision !== 'postpone');
const titles = {
    postpone: [
        'Geser potongan ini?',
        'Kasbon pindah ke akhir jadwal; penarikan upah pindah ke periode berikutnya. Jumlahnya tetap.',
        'Geser',
    ],
    waive: ['Bebaskan potongan ini?', 'Potongan ini tidak ditagih lagi. Alasannya dicatat.', 'Bebaskan'],
    dismiss: ['Tutup selisih ini?', 'Selisih dianggap sudah dijelaskan. Catatannya disimpan.', 'Tutup selisih'],
} as const;
watch(deciding, () => form.clearErrors());
const refusal = computed(() => exceptionRefusal(form.errors));
const words = computed(() => titles[deciding.value?.decision ?? 'postpone']);
</script>

<template>
    <ul class="divide-y" data-tour="pengecualian">
        <li v-for="one in exceptions" :key="one.id" class="flex flex-wrap items-center justify-between gap-3 py-3">
            <div class="min-w-0">
                <p class="font-medium">
                    {{ exceptionLabels[one.kind] }}
                    <Badge :variant="one.open ? 'destructive' : 'outline'" class="ml-1">
                        {{ one.open ? 'Terbuka' : 'Selesai' }}
                    </Badge>
                </p>
                <p class="text-sm text-muted-foreground">
                    <template v-if="one.employee">{{ one.employee }} · </template>{{ rupiah(one.amount) }}
                    <template v-if="one.note"> · {{ one.note }}</template>
                </p>
            </div>
            <div v-if="one.open && canSolve" class="flex gap-2">
                <p
                    v-if="!fixed && one.kind !== 'export_mismatch' && one.kind !== 'delivery_failed'"
                    class="max-w-56 text-sm text-muted-foreground"
                >
                    Bisa diselesaikan setelah periode dikunci.
                </p>
                <template v-else-if="one.kind === 'deduction_failed' || one.kind === 'ewa_deduction_failed'">
                    <Button size="sm" variant="outline" @click="deciding = { id: one.id, decision: 'postpone' }">
                        Geser
                    </Button>
                    <Button size="sm" variant="outline" @click="deciding = { id: one.id, decision: 'waive' }">
                        Bebaskan
                    </Button>
                </template>
                <Button v-else size="sm" variant="outline" @click="deciding = { id: one.id, decision: 'dismiss' }">
                    Tutup
                </Button>
            </div>
        </li>
    </ul>

    <ConfirmDialog
        :open="deciding !== null"
        :title="words[0]"
        :description="words[1]"
        :confirm-label="words[2]"
        :processing="form.processing"
        @update:open="deciding = $event ? deciding : null"
        @confirm="decide"
    >
        <Alert v-if="refusal.period" variant="destructive" role="alert">
            <AlertDescription>{{ refusal.period }}</AlertDescription>
        </Alert>
        <FormField v-if="asking" id="exception-note" v-slot="field" label="Alasan" :error="refusal.reason" required>
            <Textarea
                id="exception-note"
                v-model="form.note"
                maxlength="500"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
    </ConfirmDialog>
</template>
