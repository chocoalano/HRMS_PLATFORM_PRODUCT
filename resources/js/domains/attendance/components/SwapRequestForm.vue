<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDay } from '@/shared/lib/format';
import { attendanceRoutes } from '../api/routes';
import type { ShiftOffer } from '../types';

const props = defineProps<{ tenant: string; mine: ShiftOffer[]; theirs: ShiftOffer[] }>();

const form = useForm({ tenant: props.tenant, entry_id: '', colleague_entry_id: '', reason: '' });

const mineOptions = computed(() => [
    { value: '', label: 'Pilih shift Anda' },
    ...props.mine.map((one) => ({ value: one.id.toString(), label: `${formatDay(one.date)} · ${one.label}` })),
]);
const theirOptions = computed(() => [
    { value: '', label: 'Pilih shift rekan' },
    ...props.theirs.map((one) => ({
        value: one.id.toString(),
        label: `${one.name} · ${formatDay(one.date)} · ${one.label}`,
    })),
]);

function send() {
    form.post(attendanceRoutes.swaps, { preserveScroll: true, onSuccess: () => form.reset() });
}
</script>

<template>
    <form novalidate class="flex flex-col gap-4" @submit.prevent="send">
        <FormField id="swap-mine" v-slot="field" label="Shift Anda" :error="form.errors.entry_id" required>
            <OptionSelect
                id="swap-mine"
                v-model="form.entry_id"
                class="w-full"
                :options="mineOptions"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
        <FormField
            id="swap-theirs"
            v-slot="field"
            label="Ditukar dengan"
            hint="Hanya rekan satu departemen yang punya akun."
            :error="form.errors.colleague_entry_id"
            required
        >
            <OptionSelect
                id="swap-theirs"
                v-model="form.colleague_entry_id"
                class="w-full"
                :options="theirOptions"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
        <FormField id="swap-reason" v-slot="field" label="Alasan" :error="form.errors.reason" required>
            <Textarea
                id="swap-reason"
                v-model="form.reason"
                maxlength="300"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
        <Button type="submit" class="self-start" :disabled="form.processing">Kirim ke rekan</Button>
    </form>
</template>
