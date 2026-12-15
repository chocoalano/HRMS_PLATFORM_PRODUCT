<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { attendanceRoutes } from '../api/routes';
import { swapLabels } from '../schemas/labels';
import type { Swap } from '../types';
import SwapSummary from './SwapSummary.vue';

const props = defineProps<{ tenant: string; swaps: Swap[] }>();

const form = useForm({ tenant: props.tenant, agree: true });
/** Which one is being sent, so that only its buttons wait. */
const sending = ref<number | null>(null);
const refused = computed(() => (form.errors as Record<string, string | undefined>).swap);

const done = () => {
    sending.value = null;
};

function answer(id: number, agree: boolean) {
    sending.value = id;
    form.agree = agree;
    form.put(attendanceRoutes.swap(id), { preserveScroll: true, onFinish: done });
}

function cancel(id: number) {
    sending.value = id;
    form.delete(attendanceRoutes.swap(id), { preserveScroll: true, onFinish: done });
}

const state = (swap: Swap) => (swap.lapsed ? 'Kedaluwarsa' : swapLabels[swap.status]);
</script>

<template>
    <Notice v-if="refused" tone="danger" class="mb-3">{{ refused }}</Notice>
    <p v-if="!swaps.length" class="text-sm text-muted-foreground">Belum ada permintaan tukar.</p>
    <ul v-else class="divide-y">
        <li v-for="one in swaps" :key="one.id" class="flex flex-col gap-2 py-4 first:pt-0">
            <Badge :variant="one.status === 'rejected' || one.status === 'declined' ? 'destructive' : 'outline'">
                {{ state(one) }}
            </Badge>
            <SwapSummary :swap="one" />
            <div v-if="one.can_answer || one.can_cancel" class="flex flex-wrap gap-2">
                <template v-if="one.can_answer">
                    <Button size="sm" :disabled="sending === one.id" @click="answer(one.id, true)">Setuju tukar</Button>
                    <Button size="sm" variant="outline" :disabled="sending === one.id" @click="answer(one.id, false)">
                        Tidak bisa
                    </Button>
                </template>
                <Button
                    v-if="one.can_cancel"
                    size="sm"
                    variant="outline"
                    :disabled="sending === one.id"
                    @click="cancel(one.id)"
                >
                    Batalkan
                </Button>
            </div>
        </li>
    </ul>
</template>
