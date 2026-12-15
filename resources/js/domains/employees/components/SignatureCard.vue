<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { DownloadIcon, FilePenLineIcon, SendIcon, Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { formatDateTime } from '@/shared/lib/format';
import { employeeRoutes } from '../api/routes';
import { useSignatureActions } from '../composables/useSignatureActions';
import type { DocumentTemplate, SignatureRequest } from '../types';
import SignatureBadge from './SignatureBadge.vue';

const props = defineProps<{
    tenant: string;
    employeeId: number;
    requests: SignatureRequest[];
    templates: DocumentTemplate[];
}>();

const { draft, prepare, dispatch, sending, send, discarding, removing, discard } = useSignatureActions(
    props.tenant,
    () => props.employeeId,
);

const choices = computed(() => [
    { value: '', label: 'Pilih templat' },
    ...props.templates.map((template) => ({ value: String(template.id), label: template.name })),
]);
const page = usePage();
const refused = computed(() => page.props.errors.state);

function progress(request: SignatureRequest): string {
    if (request.signed_at) {
        return `Ditandatangani ${request.signer_name ?? 'karyawan'} pada ${formatDateTime(request.signed_at)}`;
    }
    if (request.declined_at) {
        return `Ditolak pada ${formatDateTime(request.declined_at)}: ${request.decline_reason ?? ''}`;
    }
    if (request.hr_signed_at) {
        return `Dikirim ${request.hr_name ?? 'HR'} pada ${formatDateTime(request.hr_signed_at)}`;
    }

    return `Draf dibuat ${formatDateTime(request.created_at)}`;
}
</script>

<template>
    <Card>
        <CardHeader class="flex flex-col gap-1">
            <h2 class="text-base font-medium">Tanda tangan dokumen</h2>
            <CardDescription>Kontrak dan surat peringatan yang ditandatangani di aplikasi.</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-5">
            <Notice tone="warning">
                Simulasi: tanda tangan di sini belum tersertifikasi. Untuk dokumen yang mengikat secara hukum, pakai
                penyedia tanda tangan elektronik resmi.
            </Notice>
            <Notice v-if="refused" tone="danger">{{ refused }}</Notice>

            <p v-if="!templates.length" class="text-sm">
                Belum ada templat.
                <Link :href="employeeRoutes.documentTemplates" class="font-medium underline">Buat templat dokumen</Link>
                lebih dulu.
            </p>
            <form v-else class="flex flex-col gap-4 rounded-md border p-4" @submit.prevent="prepare">
                <div class="grid gap-4 sm:grid-cols-3">
                    <FormField id="template" v-slot="field" label="Templat" :error="draft.errors.template">
                        <OptionSelect
                            id="template"
                            v-model="draft.template"
                            class="w-full"
                            :options="choices"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="start_date" label="Tanggal mulai (bila dipakai)" :error="draft.errors.start_date">
                        <DatePicker id="start_date" v-model="draft.start_date" />
                    </FormField>
                    <FormField id="end_date" label="Tanggal berakhir (bila dipakai)" :error="draft.errors.end_date">
                        <DatePicker id="end_date" v-model="draft.end_date" />
                    </FormField>
                </div>
                <Button type="submit" class="w-fit" :disabled="draft.processing || !draft.template">
                    <FilePenLineIcon aria-hidden="true" />
                    {{ draft.processing ? 'Menyiapkan…' : 'Buat draf' }}
                </Button>
            </form>

            <p v-if="!requests.length" class="text-sm text-muted-foreground">Belum ada dokumen untuk ditandatangani.</p>
            <ul v-else class="flex flex-col gap-3">
                <li v-for="request in requests" :key="request.id" class="flex flex-col gap-2 rounded-md border p-4">
                    <div class="flex flex-wrap items-start justify-between gap-2">
                        <div class="min-w-0">
                            <h3 class="text-sm font-medium break-words">{{ request.title }}</h3>
                            <p class="text-sm text-muted-foreground">{{ progress(request) }}</p>
                        </div>
                        <SignatureBadge :state="request.state" />
                    </div>

                    <template v-if="request.state === 'draft'">
                        <p class="max-h-60 overflow-y-auto rounded-md bg-muted p-3 text-sm whitespace-pre-line">
                            {{ request.letter }}
                        </p>
                        <div class="flex flex-wrap gap-2">
                            <ConfirmDialog
                                :open="sending === request.id"
                                title="Tandatangani dan kirim?"
                                description="Nama Anda dicatat sebagai penanda tangan dari perusahaan, lalu karyawan diminta menandatangani. Isi dokumen tidak bisa diubah lagi."
                                confirm-label="Tandatangani & kirim"
                                :processing="dispatch.processing"
                                @update:open="sending = $event ? request.id : null"
                                @confirm="send(request.id)"
                            >
                                <template #trigger>
                                    <Button size="sm">
                                        <SendIcon aria-hidden="true" />
                                        Tandatangani & kirim
                                    </Button>
                                </template>
                            </ConfirmDialog>
                            <ConfirmDialog
                                :open="removing === request.id"
                                title="Buang draf ini?"
                                :description="`Draf ${request.title} dihapus. Templatnya tetap ada.`"
                                confirm-label="Buang draf"
                                destructive
                                :processing="discarding.processing"
                                @update:open="removing = $event ? request.id : null"
                                @confirm="discard(request.id)"
                            >
                                <template #trigger>
                                    <Button variant="outline" size="sm">
                                        <Trash2Icon aria-hidden="true" />
                                        Buang draf
                                    </Button>
                                </template>
                            </ConfirmDialog>
                        </div>
                    </template>

                    <!-- A plain link: the answer is a file, not a page. -->
                    <Button v-if="request.document_id" as-child variant="outline" size="sm" class="w-fit">
                        <a :href="employeeRoutes.document(employeeId, request.document_id)">
                            <DownloadIcon aria-hidden="true" />
                            Unduh salinan bertanda tangan
                        </a>
                    </Button>
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
