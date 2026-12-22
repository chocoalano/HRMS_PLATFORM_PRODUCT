<script setup lang="ts">
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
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
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { Progress } from '@/shared/components/ui/progress';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import type { useLessonForm } from '../composables/useLessonForms';
import { fileAccept, fileHint, hasFile, kindLabels, options } from '../schemas/lms';
import type { LessonKind, Limits } from '../types/lms';

const props = defineProps<{ editor: ReturnType<typeof useLessonForm>; limits: Limits }>();
const { form, editing, mode, problem, save } = props.editor;

const kinds = options(kindLabels);
const fileKind = computed(() => (mode.value !== 'edit' && hasFile(form.kind) ? form.kind : null));
const titles = { add: 'Materi baru', edit: 'Ubah materi', file: 'Ganti berkas' };
const refusal = computed(() => (form.errors as Record<string, string>).status);
</script>

<template>
    <Dialog v-model:open="editing">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>{{ titles[mode] }}</DialogTitle>
                <DialogDescription>
                    {{ mode === 'file' ? form.title : 'Satu materi berisi satu video, dokumen, tautan, atau tulisan.' }}
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <FormField
                    v-if="mode === 'add'"
                    id="lesson-kind"
                    v-slot="field"
                    label="Jenis"
                    :error="form.errors.kind"
                >
                    <OptionSelect
                        id="lesson-kind"
                        :model-value="form.kind"
                        class="w-full"
                        :options="kinds"
                        :aria-describedby="field.describedby"
                        @update:model-value="
                            (value) => {
                                form.kind = value as LessonKind;
                                form.file = null;
                            }
                        "
                    />
                </FormField>
                <FormField
                    v-if="mode !== 'file'"
                    id="lesson-title"
                    v-slot="field"
                    label="Judul materi"
                    required
                    :error="form.errors.title"
                >
                    <Input
                        id="lesson-title"
                        v-model="form.title"
                        maxlength="150"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    v-if="mode !== 'file' && form.kind === 'text'"
                    id="lesson-body"
                    v-slot="field"
                    label="Isi materi"
                    hint="Tulisan biasa; baris baru dipertahankan."
                    required
                    :error="form.errors.body"
                >
                    <Textarea
                        id="lesson-body"
                        v-model="form.body"
                        rows="8"
                        maxlength="20000"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    v-if="mode !== 'file' && form.kind === 'link'"
                    id="lesson-url"
                    v-slot="field"
                    label="Tautan"
                    hint="Alamat yang diawali http:// atau https://."
                    required
                    :error="form.errors.url"
                >
                    <Input
                        id="lesson-url"
                        v-model="form.url"
                        type="url"
                        maxlength="2000"
                        placeholder="https://"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    v-if="fileKind"
                    id="lesson-file"
                    v-slot="field"
                    label="Berkas"
                    :hint="fileHint(fileKind, limits)"
                    required
                    :error="problem || form.errors.file"
                >
                    <FilePicker
                        id="lesson-file"
                        v-model="form.file"
                        :accept="fileAccept[fileKind]"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div v-if="form.progress" role="status" class="flex flex-col gap-1">
                    <Progress :model-value="form.progress.percentage ?? 0" aria-label="Kemajuan unggah" />
                    <span class="text-sm text-muted-foreground">
                        Mengunggah {{ Math.round(form.progress.percentage ?? 0) }}%. Jangan tutup halaman ini.
                    </span>
                </div>
                <DialogFooter>
                    <Button type="button" variant="ghost" :disabled="form.processing" @click="editing = false">
                        Batal
                    </Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
