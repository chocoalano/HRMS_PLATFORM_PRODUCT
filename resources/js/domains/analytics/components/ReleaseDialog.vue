<script setup lang="ts">
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { useRelease } from '../composables/useGovernance';
import { holdScopeText } from '../schemas/audit';
import type { LegalHold } from '../types';

/** Letting a hold go. What it kept is counted again as what could be let go; nothing is deleted. */
const props = defineProps<{
    tenant: string;
    hold: LegalHold | null;
    errors?: Record<string, string | undefined>;
}>();

const open = defineModel<boolean>('open', { default: false });

const { form, problems, release } = useRelease(props.tenant);
const reasonError = computed(() => problems.value.reason ?? form.errors.reason ?? props.errors?.reason);

function submit() {
    if (props.hold) {
        release(props.hold.id, () => {
            open.value = false;
        });
    }
}
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90svh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Lepas penahanan</DialogTitle>
                <DialogDescription>
                    Baris yang ditahan kembali masuk hitungan baris yang layak dilepas bila sudah lewat masa simpannya.
                    Melepas penahanan tidak menghapus apa pun, dan alasannya tersimpan bersama penahanan itu.
                </DialogDescription>
            </DialogHeader>

            <form v-if="hold" class="flex flex-col gap-4" @submit.prevent="submit">
                <p class="rounded-md border bg-muted/40 p-3 text-sm">
                    <span class="font-medium">{{ holdScopeText(hold.scope) }}</span>
                    <span class="block text-muted-foreground">{{ hold.reason }}</span>
                </p>
                <FormField
                    id="release-reason"
                    v-slot="field"
                    label="Alasan melepas"
                    required
                    :error="reasonError"
                    hint="Paling banyak 500 karakter."
                >
                    <Textarea
                        id="release-reason"
                        v-model="form.reason"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Lepas penahanan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
