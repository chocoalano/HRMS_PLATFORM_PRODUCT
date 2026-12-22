<script setup lang="ts">
import { PlusIcon, Trash2Icon } from '@lucide/vue';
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
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import type { useQuestionForm } from '../composables/useQuestionForm';
import { MAX_OPTIONS, options, questionKindLabels } from '../schemas/lms';
import type { QuestionKind } from '../types/lms';

const props = defineProps<{ editor: ReturnType<typeof useQuestionForm> }>();
const { form, editing, changing, problem, setKind, addOption, removeOption, save } = props.editor;

/** A server error names one field, which the form's type does not list. */
const refused = computed(() => form.errors as Record<string, string | undefined>);
</script>

<template>
    <Dialog v-model:open="editing">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>{{ changing === null ? 'Soal baru' : 'Ubah soal' }}</DialogTitle>
                <DialogDescription>
                    Perubahan berlaku untuk kuis yang diterbitkan sesudahnya. Yang sudah terbit tidak berubah.
                </DialogDescription>
            </DialogHeader>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <FormField id="question-kind" v-slot="field" label="Jenis soal" :error="refused.kind">
                    <OptionSelect
                        id="question-kind"
                        :model-value="form.kind"
                        :options="options(questionKindLabels)"
                        :aria-describedby="field.describedby"
                        @update:model-value="(value) => setKind(value as QuestionKind)"
                    />
                </FormField>
                <FormField
                    id="question-topic"
                    v-slot="field"
                    label="Topik"
                    hint="Untuk mengelompokkan bank soal. Boleh kosong."
                    :error="refused.topic"
                >
                    <Input
                        id="question-topic"
                        v-model="form.topic"
                        maxlength="100"
                        placeholder="Mis. Keselamatan kerja"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="question-text"
                    v-slot="field"
                    label="Soal"
                    required
                    :error="problem.question || refused.question"
                >
                    <Textarea
                        id="question-text"
                        v-model="form.question"
                        maxlength="1000"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-col gap-2">
                    <p id="question-answers" class="text-sm font-medium">
                        {{ form.kind === 'choice' ? 'Pilihan jawaban' : 'Jawaban yang benar' }}
                    </p>
                    <p v-if="form.kind === 'choice'" class="text-sm text-muted-foreground">
                        Tandai lingkaran di sebelah jawaban yang benar. Urutan diacak saat dikerjakan.
                    </p>
                    <RadioGroup v-model="form.correct" aria-labelledby="question-answers" class="gap-2">
                        <template v-if="form.kind === 'choice'">
                            <div v-for="(_, at) in form.options" :key="at" class="flex items-center gap-2">
                                <RadioGroupItem
                                    :id="`question-correct-${at}`"
                                    :value="String(at)"
                                    :aria-label="`Pilihan ${at + 1} benar`"
                                />
                                <Input
                                    v-model="form.options[at]"
                                    maxlength="300"
                                    :aria-label="`Pilihan ${at + 1}`"
                                    :placeholder="`Pilihan ${at + 1}`"
                                />
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    :disabled="form.options.length <= 2"
                                    :aria-label="`Hapus pilihan ${at + 1}`"
                                    @click="removeOption(at)"
                                >
                                    <Trash2Icon aria-hidden="true" />
                                </Button>
                            </div>
                        </template>
                        <template v-else>
                            <div v-for="(word, at) in ['Benar', 'Salah']" :key="word" class="flex items-center gap-3">
                                <RadioGroupItem :id="`question-correct-${at}`" :value="String(at)" />
                                <Label :for="`question-correct-${at}`" class="font-normal">{{ word }}</Label>
                            </div>
                        </template>
                    </RadioGroup>
                    <Button
                        v-if="form.kind === 'choice' && form.options.length < MAX_OPTIONS"
                        type="button"
                        variant="outline"
                        size="sm"
                        class="self-start"
                        @click="addOption"
                    >
                        <PlusIcon aria-hidden="true" />
                        Tambah pilihan
                    </Button>
                    <p
                        v-if="problem.options || refused.options || problem.correct || refused.correct"
                        role="alert"
                        class="text-sm text-destructive"
                    >
                        {{ problem.options || refused.options || problem.correct || refused.correct }}
                    </p>
                </div>
                <DialogFooter>
                    <Button type="button" variant="ghost" @click="editing = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan soal
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
