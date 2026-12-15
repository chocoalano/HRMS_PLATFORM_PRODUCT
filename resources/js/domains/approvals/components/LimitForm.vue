<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import { approvalRoutes } from '../api/routes';
import { queueLabels } from '../schemas/labels';
import type { Limit } from '../types';

/** How long one of the other queues may wait. */
const props = defineProps<{ tenant: string; limit: Limit }>();

const form = useForm({
    tenant: props.tenant,
    queue: props.limit.queue,
    hours: props.limit.hours === null ? '' : String(props.limit.hours),
});

function save() {
    form.transform((data) => ({ ...data, hours: data.hours === '' ? null : Number(data.hours) })).put(
        approvalRoutes.limits,
        { preserveScroll: true },
    );
}
</script>

<template>
    <form novalidate @submit.prevent="save">
        <FormField
            :id="`limit-${limit.queue}`"
            v-slot="field"
            :label="queueLabels[limit.queue]"
            :error="form.errors.hours"
        >
            <div class="flex items-center gap-2">
                <Input
                    :id="`limit-${limit.queue}`"
                    v-model="form.hours"
                    type="number"
                    inputmode="numeric"
                    min="1"
                    max="720"
                    placeholder="Tanpa batas"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
                <span class="text-sm text-muted-foreground">jam</span>
                <Button type="submit" variant="outline" :disabled="form.processing" :aria-busy="form.processing">
                    <Spinner v-if="form.processing" />
                    Simpan
                </Button>
            </div>
        </FormField>
    </form>
</template>
