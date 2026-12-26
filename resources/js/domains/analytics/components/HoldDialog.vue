<script setup lang="ts">
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { DatePicker } from '@/shared/components/ui/date-picker';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { useHold } from '../composables/useGovernance';
import type { HoldDraft } from '../types';

/**
 * A legal hold keeps what its scope names out of the count of rows that could be let go. It deletes
 * nothing, and it is let go again with a reason.
 */
const props = defineProps<{
    tenant: string;
    /** What a row it was opened from names, or nothing when it is written from scratch. */
    initial?: Partial<HoldDraft>;
    errors?: Record<string, string | undefined>;
}>();

const open = defineModel<boolean>('open', { default: false });

const { form, problems, place } = useHold(props.tenant, props.initial);
const problem = (field: keyof HoldDraft | 'scope') =>
    problems.value[field as keyof HoldDraft] ?? form.errors[field as keyof HoldDraft] ?? props.errors?.[field];
const scopes = computed(() => [
    { value: 'object', label: 'Satu objek' },
    { value: 'actor', label: 'Satu pelaku' },
    { value: 'period', label: 'Satu periode' },
]);

function submit() {
    place(() => {
        open.value = false;
    });
}
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90svh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Pasang penahanan</DialogTitle>
                <DialogDescription>
                    Penahanan tidak menghapus apa pun. Ia hanya mengeluarkan baris yang dicakupnya dari hitungan baris
                    yang layak dilepas, selama penahanan berlaku.
                </DialogDescription>
            </DialogHeader>

            <form class="flex flex-col gap-4" @submit.prevent="submit">
                <FormField id="hold-scope" label="Yang ditahan" :error="problem('scope')">
                    <OptionSelect id="hold-scope" v-model="form.scope" :options="scopes" />
                </FormField>
                <FormField
                    v-if="form.scope === 'object'"
                    id="hold-object"
                    v-slot="field"
                    label="Objek"
                    :error="problem('object')"
                    hint="Jenis dan nomor, misalnya employee:7."
                >
                    <Input
                        id="hold-object"
                        v-model="form.object"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    v-else-if="form.scope === 'actor'"
                    id="hold-actor"
                    v-slot="field"
                    label="ID akun pelaku"
                    :error="problem('actor')"
                    hint="Klik nama pelaku di jejak audit, atau pasang dari barisnya dengan Tahan pelaku."
                >
                    <Input
                        id="hold-actor"
                        v-model="form.actor"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div v-else class="grid gap-4 sm:grid-cols-2">
                    <FormField id="hold-from" label="Dari tanggal" :error="problem('from')">
                        <DatePicker id="hold-from" v-model="form.from" />
                    </FormField>
                    <FormField id="hold-until" label="Sampai tanggal" :error="problem('until')">
                        <DatePicker id="hold-until" v-model="form.until" />
                    </FormField>
                </div>
                <FormField
                    id="hold-reason"
                    v-slot="field"
                    label="Alasan"
                    required
                    :error="problem('reason')"
                    hint="Mengapa baris ini harus dipertahankan, misalnya nomor perkara. Paling banyak 500 karakter."
                >
                    <Textarea
                        id="hold-reason"
                        v-model="form.reason"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Pasang penahanan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
