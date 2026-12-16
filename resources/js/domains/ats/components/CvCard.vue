<script setup lang="ts">
import { DownloadIcon, FileTextIcon, UploadIcon } from '@lucide/vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Progress } from '@/shared/components/ui/progress';
import { Spinner } from '@/shared/components/ui/spinner';
import { candidateRoutes } from '../api/candidates';
import { useCvForm } from '../composables/useCandidates';

const props = defineProps<{ tenant: string; id: number; cv: { name: string } | null }>();

const { form, pick, save } = useCvForm(props.tenant, () => props.id);
</script>

<template>
    <Card data-tour="cv">
        <CardHeader>
            <h2 class="text-base font-medium">CV</h2>
            <CardDescription
                >PDF atau DOCX, paling besar 5 MB. Disimpan terenkripsi; setiap unduhan tercatat.</CardDescription
            >
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <div v-if="cv" class="flex flex-wrap items-center justify-between gap-2">
                <p class="flex min-w-0 items-center gap-2 text-sm">
                    <FileTextIcon aria-hidden="true" class="size-4 shrink-0 text-muted-foreground" />
                    <span class="min-w-0 break-all">{{ cv.name }}</span>
                </p>
                <Button as-child variant="outline" size="sm">
                    <a :href="candidateRoutes.cv(id)" download>
                        <DownloadIcon aria-hidden="true" />
                        Unduh CV
                    </a>
                </Button>
            </div>
            <p v-else class="text-sm text-muted-foreground">Belum ada CV.</p>

            <form novalidate class="flex flex-col gap-3" @submit.prevent="save">
                <FormField id="cv-file" v-slot="field" :label="cv ? 'Ganti CV' : 'Unggah CV'" :error="form.errors.file">
                    <FilePicker
                        id="cv-file"
                        :model-value="form.file"
                        accept=".pdf,.docx"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                        @update:model-value="pick"
                    />
                </FormField>
                <Progress v-if="form.progress" :model-value="form.progress.percentage" aria-label="Mengunggah CV" />
                <Button
                    v-if="form.file"
                    type="submit"
                    class="w-fit"
                    :disabled="form.processing || Boolean(form.errors.file)"
                    :aria-busy="form.processing"
                >
                    <Spinner v-if="form.processing" />
                    <UploadIcon v-else aria-hidden="true" />
                    Unggah
                </Button>
            </form>
        </CardContent>
    </Card>
</template>
