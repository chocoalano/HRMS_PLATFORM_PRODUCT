<script setup lang="ts">
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import { useSlaTarget } from '../composables/useIncidents';
import type { SlaTarget } from '../types';

/** The targets of one severity. Left empty, there is no target and no clock for it. */
const props = defineProps<{ tenant: string; target: SlaTarget }>();

const { form, problems, save } = useSlaTarget(props.tenant, props.target);
const error = (field: 'respond_minutes' | 'restore_minutes') =>
    problems.value[field] ?? (form.errors as Record<string, string | undefined>)[field];
</script>

<template>
    <form novalidate class="grid items-start gap-4 sm:grid-cols-[4rem_1fr_1fr_auto]" @submit.prevent="save">
        <p class="pt-2 text-sm font-medium">{{ target.severity }}</p>
        <FormField
            :id="`sla-${target.severity}-respond`"
            v-slot="field"
            :label="`Respons ${target.severity} (menit)`"
            :error="error('respond_minutes')"
        >
            <Input
                :id="`sla-${target.severity}-respond`"
                v-model="form.respond_minutes"
                type="number"
                min="1"
                inputmode="numeric"
                placeholder="Kosong: tanpa target"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
        <FormField
            :id="`sla-${target.severity}-restore`"
            v-slot="field"
            :label="`Pemulihan ${target.severity} (menit)`"
            :error="error('restore_minutes')"
        >
            <Input
                :id="`sla-${target.severity}-restore`"
                v-model="form.restore_minutes"
                type="number"
                min="1"
                inputmode="numeric"
                placeholder="Kosong: tanpa target"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
        <Button
            type="submit"
            variant="outline"
            class="sm:mt-7"
            :disabled="form.processing"
            :aria-busy="form.processing"
        >
            <Spinner v-if="form.processing" />
            Simpan
        </Button>
    </form>
</template>
