<script setup lang="ts">
import { DownloadIcon, FileTextIcon, Trash2Icon, UploadIcon } from '@lucide/vue';
import { ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Progress } from '@/shared/components/ui/progress';
import { Spinner } from '@/shared/components/ui/spinner';
import { candidateRoutes } from '../api/candidates';
import { useCvForm } from '../composables/useCandidates';

const props = defineProps<{
    tenant: string;
    id: number;
    cv: { name: string } | null;
    sharedCv: { name: string } | null;
}>();

const { form, pick, save } = useCvForm(props.tenant, () => props.id);
const shared = useCvForm(props.tenant, () => props.id, candidateRoutes.sharedCv);
const removing = ref(false);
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

            <div class="flex flex-col gap-3 border-t pt-4" data-tour="cv-tanpa-kontak">
                <div>
                    <h3 class="text-sm font-medium">CV tanpa kontak (opsional)</h3>
                    <p class="text-sm text-muted-foreground">
                        Versi yang boleh dibaca pewawancara. Hapus sendiri email, nomor telepon, dan alamat sebelum
                        mengunggah: aplikasi tidak memeriksa isinya.
                    </p>
                </div>
                <div v-if="sharedCv" class="flex flex-wrap items-center justify-between gap-2">
                    <p class="flex min-w-0 items-center gap-2 text-sm">
                        <FileTextIcon aria-hidden="true" class="size-4 shrink-0 text-muted-foreground" />
                        <span class="min-w-0 break-all">{{ sharedCv.name }}</span>
                    </p>
                    <span class="flex flex-wrap gap-2">
                        <Button as-child variant="outline" size="sm">
                            <a :href="candidateRoutes.sharedCv(id)" download>
                                <DownloadIcon aria-hidden="true" />
                                Unduh
                            </a>
                        </Button>
                        <Button variant="ghost" size="sm" @click="removing = true">
                            <Trash2Icon aria-hidden="true" />
                            Hapus
                        </Button>
                    </span>
                </div>
                <form novalidate class="flex flex-col gap-3" @submit.prevent="shared.save">
                    <FormField
                        id="cv-shared-file"
                        v-slot="field"
                        :label="sharedCv ? 'Ganti CV tanpa kontak' : 'Unggah CV tanpa kontak'"
                        :error="shared.form.errors.file"
                    >
                        <FilePicker
                            id="cv-shared-file"
                            :model-value="shared.form.file"
                            accept=".pdf,.docx"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="shared.pick"
                        />
                    </FormField>
                    <Button
                        v-if="shared.form.file"
                        type="submit"
                        class="w-fit"
                        :disabled="shared.form.processing || Boolean(shared.form.errors.file)"
                        :aria-busy="shared.form.processing"
                    >
                        <Spinner v-if="shared.form.processing" />
                        <UploadIcon v-else aria-hidden="true" />
                        Unggah
                    </Button>
                </form>
            </div>
        </CardContent>
    </Card>

    <ConfirmDialog
        v-model:open="removing"
        title="Hapus CV tanpa kontak?"
        description="Pewawancara tidak lagi bisa membacanya. CV lengkap tidak berubah."
        confirm-label="Hapus"
        destructive
        :processing="shared.removal.processing"
        @confirm="shared.remove(() => (removing = false))"
    />
</template>
