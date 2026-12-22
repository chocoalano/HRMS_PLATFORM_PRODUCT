<script setup lang="ts">
import { computed, ref, watch } from 'vue';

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
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import type { useFeedbackForm } from '../composables/useFeedback';
import { visibilityChoices } from '../schemas/performance';
import type { PersonOption } from '../types/performance';

const props = defineProps<{
    writer: ReturnType<typeof useFeedbackForm>;
    people: PersonOption[];
    title: string;
    /** Only kudos: there is no class to choose. */
    kudos?: boolean;
}>();

const { form, open, errorOf, send } = props.writer;

const search = ref('');
watch(open, () => (search.value = ''));
const chosen = computed(() => props.people.find((one) => one.id === form.recipient_id));
/** A company has many people; the first few that match are enough to pick from. */
const found = computed(() => {
    const word = search.value.trim().toLowerCase();

    return props.people.filter((one) => `${one.name} ${one.number}`.toLowerCase().includes(word)).slice(0, 8);
});
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>{{ title }}</DialogTitle>
                <DialogDescription>
                    {{
                        kudos
                            ? 'Kudos tampil di dinding dan bisa dibaca seluruh perusahaan.'
                            : 'Nama Anda tampil pada umpan balik yang Anda kirim.'
                    }}
                </DialogDescription>
            </DialogHeader>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="send">
                <FormField
                    id="feedback-person"
                    v-slot="field"
                    label="Untuk"
                    required
                    :hint="chosen ? `Dipilih: ${chosen.name}` : 'Cari lalu pilih satu orang.'"
                    :error="errorOf('recipient_id')"
                >
                    <Input
                        id="feedback-person"
                        v-model="search"
                        type="search"
                        placeholder="Cari nama atau nomor karyawan"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                    <ul class="max-h-40 divide-y overflow-y-auto rounded-lg border">
                        <li v-for="one in found" :key="one.id">
                            <Button
                                type="button"
                                :variant="one.id === form.recipient_id ? 'secondary' : 'ghost'"
                                class="h-auto w-full justify-start py-2 text-left whitespace-normal"
                                :aria-pressed="one.id === form.recipient_id"
                                @click="form.recipient_id = one.id"
                            >
                                {{ one.name }}
                                <span class="text-muted-foreground">({{ one.number }})</span>
                            </Button>
                        </li>
                        <li v-if="!found.length" class="px-3 py-2 text-sm text-muted-foreground">
                            Tidak ada karyawan yang cocok.
                        </li>
                    </ul>
                </FormField>

                <div role="group" aria-labelledby="feedback-visibility" v-if="!kudos" class="flex flex-col gap-2">
                    <p id="feedback-visibility" class="text-sm font-medium">Siapa yang boleh membaca</p>
                    <RadioGroup v-model="form.visibility">
                        <div v-for="one in visibilityChoices" :key="one.value" class="flex items-start gap-3">
                            <RadioGroupItem :id="`visibility-${one.value}`" :value="one.value" class="mt-0.5" />
                            <Label :for="`visibility-${one.value}`" class="flex flex-col items-start gap-0.5">
                                {{ one.label }}
                                <span class="font-normal text-muted-foreground">{{ one.hint }}</span>
                            </Label>
                        </div>
                    </RadioGroup>
                    <p v-if="errorOf('visibility')" class="text-sm text-destructive">{{ errorOf('visibility') }}</p>
                </div>

                <FormField
                    id="feedback-text"
                    v-slot="field"
                    :label="kudos ? 'Ucapan' : 'Umpan balik'"
                    required
                    :error="errorOf('feedback_text')"
                >
                    <Textarea
                        id="feedback-text"
                        v-model="form.feedback_text"
                        rows="4"
                        maxlength="2000"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="ghost" @click="open = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Kirim
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
