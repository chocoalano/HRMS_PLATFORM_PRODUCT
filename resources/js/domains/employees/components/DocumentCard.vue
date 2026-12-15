<script setup lang="ts">
import { DatePicker } from '@/shared/components/ui/date-picker';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { DownloadIcon, Trash2Icon, UploadIcon } from '@lucide/vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { employeeRoutes } from '../api/routes';
import { useDocumentActions } from '../composables/useDocumentActions';
import { documentKindLabels } from '../schemas/labels';
import type { EmployeeDocument } from '../types';
import DocumentList from './DocumentList.vue';

const props = defineProps<{
    tenant: string;
    employeeId: number;
    documents: EmployeeDocument[];
    /** Whether the person may read, add and remove the files, not only see that they exist. */
    canRead: boolean;
}>();

const { uploading, upload, choose, send, removal, removing, remove } = useDocumentActions(
    props.tenant,
    () => props.employeeId,
);

const kinds = Object.entries(documentKindLabels).map(([value, label]) => ({ value, label }));
</script>

<template>
    <Card>
        <CardHeader class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-col gap-1">
                <h2 class="text-base font-medium">Dokumen</h2>
                <CardDescription>PDF, JPG, atau PNG, paling besar 5 MB.</CardDescription>
            </div>
            <Button v-if="canRead && !uploading" variant="outline" size="sm" @click="uploading = true">
                <UploadIcon aria-hidden="true" />
                Unggah dokumen
            </Button>
        </CardHeader>
        <CardContent class="flex flex-col gap-5">
            <form v-if="uploading" class="flex flex-col gap-4 rounded-md border p-4" @submit.prevent="send">
                <div class="grid gap-4 sm:grid-cols-2">
                    <div class="flex flex-col gap-2">
                        <Label for="document_kind">Jenis dokumen</Label>
                        <OptionSelect id="document_kind" v-model="upload.kind" class="w-full" :options="kinds" />
                        <p v-if="upload.errors.kind" class="text-sm text-destructive">{{ upload.errors.kind }}</p>
                    </div>
                    <div class="flex flex-col gap-2">
                        <Label for="expires_on">Berlaku sampai (opsional)</Label>
                        <DatePicker id="expires_on" v-model="upload.expires_on" />
                        <p v-if="upload.errors.expires_on" class="text-sm text-destructive">
                            {{ upload.errors.expires_on }}
                        </p>
                    </div>
                    <div class="flex flex-col gap-2 sm:col-span-2">
                        <Label for="document_file">Berkas</Label>
                        <FilePicker
                            id="document_file"
                            :model-value="upload.file"
                            accept="application/pdf,image/jpeg,image/png"
                            @update:model-value="choose"
                        />
                        <p v-if="upload.errors.file" class="text-sm text-destructive">{{ upload.errors.file }}</p>
                    </div>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" :disabled="upload.processing">
                        {{ upload.processing ? 'Mengunggah…' : 'Unggah' }}
                    </Button>
                    <Button type="button" variant="outline" :disabled="upload.processing" @click="uploading = false">
                        Tutup
                    </Button>
                </div>
            </form>

            <DocumentList :documents="documents">
                <template #actions="{ document }">
                    <template v-if="canRead">
                        <!-- A plain link: the answer is a file, not a page. -->
                        <Button as-child variant="outline" size="sm">
                            <a :href="employeeRoutes.document(employeeId, document.id)">
                                <DownloadIcon aria-hidden="true" />
                                Unduh
                            </a>
                        </Button>
                        <ConfirmDialog
                            :open="removing === document.id"
                            title="Hapus dokumen ini?"
                            :description="`${document.name} tidak lagi tampil di data karyawan.`"
                            confirm-label="Hapus dokumen"
                            destructive
                            :processing="removal.processing"
                            @update:open="removing = $event ? document.id : null"
                            @confirm="remove(document.id)"
                        >
                            <template #trigger>
                                <Button variant="ghost" size="sm" :aria-label="`Hapus ${document.name}`">
                                    <Trash2Icon aria-hidden="true" />
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </template>
                </template>
            </DocumentList>
        </CardContent>
    </Card>
</template>
