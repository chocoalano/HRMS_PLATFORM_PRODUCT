<script setup lang="ts">
import { FilePenLineIcon, PencilIcon, PlusIcon, Trash2Icon } from '@lucide/vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { useTemplateActions } from '../../composables/useTemplateActions';
import { documentKindLabels, letterKinds, placeholderLabels } from '../../schemas/labels';
import type { DocumentTemplate } from '../../types';

const props = defineProps<{
    tenant: string;
    templates: DocumentTemplate[];
    /** The names a letter may leave blank for the server to fill. */
    placeholders: string[];
}>();

const { editing, form, start, save, removal, removing, remove } = useTemplateActions(props.tenant);

const kinds = letterKinds.map((value) => ({ value, label: documentKindLabels[value] }));
const tag = (name: string) => `{{${name}}}`;

function insert(name: string) {
    const gap = form.body === '' || /\s$/.test(form.body) ? '' : ' ';
    form.body += `${gap}${tag(name)}`;
}

const guide = {
    id: 'templat-dokumen',
    tour: [
        {
            target: 'tambah',
            title: 'Tambah templat',
            text: 'Tulis naskah sekali. Isian seperti nama karyawan diganti otomatis untuk tiap orang.',
        },
        {
            target: 'kosong',
            title: 'Belum ada templat',
            text: 'Naskah kontrak atau surat peringatan yang Anda buat muncul di sini.',
        },
        {
            target: 'daftar',
            title: 'Templat tersimpan',
            text: 'Mengubah atau menghapus templat tidak mengubah dokumen yang sudah dibuat.',
        },
    ],
    steps: [
        'Templat adalah naskah kontrak atau surat peringatan yang dipakai berulang.',
        'Tekan Tambah templat, tulis naskahnya, dan sisipkan isian seperti {{full_name}} di tempat datanya berbeda tiap orang.',
        'Untuk memakainya, buka halaman seorang karyawan, bagian Tanda tangan dokumen.',
        'Isian gaji dan batas jawaban offer hanya terisi pada offer rekrutmen, bukan pada dokumen karyawan.',
        'Mengubah atau menghapus templat tidak mengubah dokumen yang sudah dibuat.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Templat dokumen"
        description="Naskah yang dipakai untuk membuat dokumen karyawan."
    >
        <template v-if="editing === null" #actions>
            <Button data-tour="tambah" @click="start()">
                <PlusIcon aria-hidden="true" />
                Tambah templat
            </Button>
        </template>
    </PageHeader>

    <Card v-if="editing !== null" class="mb-6">
        <CardHeader>
            <h2 class="text-base font-medium">{{ editing === 'new' ? 'Templat baru' : 'Ubah templat' }}</h2>
        </CardHeader>
        <CardContent>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save">
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField id="name" v-slot="field" label="Nama templat" :error="form.errors.name" required>
                        <Input
                            id="name"
                            v-model="form.name"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="kind" v-slot="field" label="Jenis dokumen" :error="form.errors.kind">
                        <OptionSelect
                            id="kind"
                            v-model="form.kind"
                            class="w-full"
                            :options="kinds"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField id="body" v-slot="field" label="Isi dokumen" :error="form.errors.body" required>
                    <Textarea
                        id="body"
                        v-model="form.body"
                        rows="12"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-wrap items-center gap-2">
                    <p class="text-sm text-muted-foreground">Sisipkan isian:</p>
                    <Button
                        v-for="name in placeholders"
                        :key="name"
                        type="button"
                        variant="outline"
                        size="sm"
                        @click="insert(name)"
                    >
                        {{ placeholderLabels[name] ?? name }}
                        <code class="font-mono text-xs text-muted-foreground">{{ tag(name) }}</code>
                    </Button>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" :disabled="form.processing">
                        {{ form.processing ? 'Menyimpan…' : 'Simpan templat' }}
                    </Button>
                    <Button type="button" variant="outline" :disabled="form.processing" @click="editing = null">
                        Tidak jadi
                    </Button>
                </div>
            </form>
        </CardContent>
    </Card>

    <p v-if="editing === null" class="mb-4 flex flex-wrap gap-x-4 gap-y-1 text-sm text-muted-foreground">
        <span>Isian yang bisa dipakai:</span>
        <span v-for="name in placeholders" :key="name">
            {{ placeholderLabels[name] ?? name }} <code class="font-mono text-xs">{{ tag(name) }}</code>
        </span>
    </p>

    <Empty data-tour="kosong" v-if="!templates.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><FilePenLineIcon /></EmptyMedia>
            <EmptyTitle>Belum ada templat</EmptyTitle>
            <EmptyDescription>Buat naskah kontrak atau surat peringatan untuk dipakai berulang.</EmptyDescription>
        </EmptyHeader>
    </Empty>

    <ul data-tour="daftar" v-else class="grid items-start gap-4 lg:grid-cols-2">
        <li v-for="template in templates" :key="template.id">
            <Card>
                <CardHeader class="flex flex-wrap items-start justify-between gap-2">
                    <div class="flex min-w-0 flex-col gap-1">
                        <h2 class="text-base font-medium break-words">{{ template.name }}</h2>
                        <Badge variant="secondary" class="w-fit">{{ documentKindLabels[template.kind] }}</Badge>
                    </div>
                    <div class="flex gap-1">
                        <Button
                            variant="outline"
                            size="sm"
                            :aria-label="`Ubah ${template.name}`"
                            @click="start(template)"
                        >
                            <PencilIcon aria-hidden="true" />
                        </Button>
                        <ConfirmDialog
                            :open="removing === template.id"
                            title="Hapus templat ini?"
                            :description="`${template.name} tidak bisa dipakai lagi. Dokumen yang sudah dibuat tetap ada.`"
                            confirm-label="Hapus templat"
                            destructive
                            :processing="removal.processing"
                            @update:open="removing = $event ? template.id : null"
                            @confirm="remove(template.id)"
                        >
                            <template #trigger>
                                <Button variant="ghost" size="sm" :aria-label="`Hapus ${template.name}`">
                                    <Trash2Icon aria-hidden="true" />
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </div>
                </CardHeader>
                <CardContent>
                    <p class="line-clamp-4 text-sm whitespace-pre-line text-muted-foreground">{{ template.body }}</p>
                </CardContent>
            </Card>
        </li>
    </ul>
</template>
