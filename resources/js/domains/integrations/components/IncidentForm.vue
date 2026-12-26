<script setup lang="ts">
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { OptionSelect } from '@/shared/components/ui/select';
import {
    Sheet,
    SheetContent,
    SheetDescription,
    SheetFooter,
    SheetHeader,
    SheetTitle,
} from '@/shared/components/ui/sheet';
import { Spinner } from '@/shared/components/ui/spinner';
import { useIncidentForm } from '../composables/useIncidents';
import { referenceKindLabels, severityChoices } from '../schemas/labels';
import { TITLE_MAX } from '../schemas/incident';
import type { ReferenceKind } from '../types';

/** An incident support opens by hand, for a trouble with a connection that nothing opened by itself. */
const props = defineProps<{ tenant: string; errors?: Record<string, string | undefined> }>();

const open = defineModel<boolean>('open', { default: false });

const { form, problems, open: send } = useIncidentForm(props.tenant);
const problem = (field: 'title' | 'reference_kind' | 'reference_id') =>
    problems.value[field] ?? (form.errors as Record<string, string | undefined>)[field] ?? props.errors?.[field];
const kinds = [
    { value: '', label: 'Tanpa rujukan' },
    ...(Object.keys(referenceKindLabels) as ReferenceKind[]).map((value) => ({
        value,
        label: referenceKindLabels[value],
    })),
];

function submit() {
    send(() => {
        open.value = false;
    });
}
</script>

<template>
    <Sheet v-model:open="open">
        <SheetContent class="w-full overflow-y-auto sm:max-w-xl">
            <SheetHeader>
                <SheetTitle>Buka insiden</SheetTitle>
                <SheetDescription>
                    Catat gangguan pada sambungan ke sistem lain. Insiden juga dibuka otomatis bila antrean gagal
                    menumpuk.
                </SheetDescription>
            </SheetHeader>

            <form novalidate class="flex flex-col gap-5 px-4" @submit.prevent="submit">
                <div class="flex flex-col gap-2">
                    <p id="incident-severity" class="text-sm font-medium">Tingkat</p>
                    <RadioGroup v-model="form.severity" aria-labelledby="incident-severity" class="gap-2">
                        <div v-for="choice in severityChoices" :key="choice.value" class="flex items-center gap-2">
                            <RadioGroupItem :id="`incident-${choice.value}`" :value="choice.value" />
                            <Label :for="`incident-${choice.value}`" class="font-normal">{{ choice.label }}</Label>
                        </div>
                    </RadioGroup>
                    <p class="text-sm text-muted-foreground">
                        Tingkat menunjukkan dampaknya; jam SLA hanya berjalan bila targetnya sudah diisi.
                    </p>
                </div>

                <FormField id="incident-title" v-slot="field" label="Judul" :error="problem('title')" required>
                    <Input
                        id="incident-title"
                        v-model="form.title"
                        :maxlength="TITLE_MAX"
                        autocomplete="off"
                        placeholder="Webhook gudang data gagal sejak pagi"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>

                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="incident-reference-kind"
                        v-slot="field"
                        label="Jenis rujukan"
                        :error="problem('reference_kind')"
                    >
                        <OptionSelect
                            id="incident-reference-kind"
                            v-model="form.reference_kind"
                            class="w-full"
                            :options="kinds"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="incident-reference-id"
                        v-slot="field"
                        label="Nomor rujukan"
                        :error="problem('reference_id')"
                    >
                        <Input
                            id="incident-reference-id"
                            v-model="form.reference_id"
                            maxlength="64"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>

                <SheetFooter class="px-0">
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Buka insiden
                    </Button>
                </SheetFooter>
            </form>
        </SheetContent>
    </Sheet>
</template>
