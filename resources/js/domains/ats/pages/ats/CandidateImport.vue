<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { DownloadIcon, FileSearchIcon, UploadIcon } from '@lucide/vue';
import { nextTick, ref, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Progress } from '@/shared/components/ui/progress';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import {
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from '@/shared/components/ui/table';
import { formatNumber } from '@/shared/lib/format';
import { candidateRoutes } from '../../api/candidates';
import { useCandidateImport } from '../../composables/useCandidates';
import { consentMethodChoices, importOutcomeLabels } from '../../schemas/labels';
import type { ConsentText, ImportPreview } from '../../types/candidate';

const props = defineProps<{
    tenant: string;
    today: string;
    consent: ConsentText;
    columns: string[];
    max_rows: number;
    max_bytes: number;
    preview: ImportPreview | null;
}>();

const { form, stale, errorOf, changed, send } = useCandidateImport(props.tenant, props.max_bytes);
const maxSize = `${formatNumber(props.max_bytes / (1024 * 1024), { maximumFractionDigits: 1 })} MB`;

// A whole file says in one line how each person agreed, so a form signed by one of them cannot.
const methods = [
    { value: '', label: 'Pilih cara' },
    ...consentMethodChoices.filter((one) => one.value !== 'uploaded_form'),
];

// The server sends a line for every row; the table draws the first of them.
const SHOWN = 200;

const result = ref<HTMLElement | null>(null);
watch(
    () => props.preview,
    (preview) => {
        if (preview) void nextTick(() => result.value?.focus());
    },
);

function rowsWorthSeeing(preview: ImportPreview) {
    const order = { error: 0, duplicate: 1, new: 2 };

    return [...preview.rows].sort((a, b) => order[a.outcome] - order[b.outcome] || a.row - b.row).slice(0, SHOWN);
}

const guide = {
    id: 'candidate-import',
    tour: [
        { target: 'aturan', title: 'Mulai dari template', text: 'Unduh template, isi, dan ikuti aturan kolomnya.' },
        {
            target: 'unggah',
            title: 'Periksa dulu',
            text: 'Pilih berkas, isi cara dan tanggal persetujuan, lalu periksa. Belum ada yang disimpan.',
        },
    ],
    steps: [
        'Unduh template, isi satu baris untuk tiap kandidat, lalu pilih berkasnya.',
        'Satu cara dan tanggal persetujuan berlaku untuk seluruh berkas. Kelompokkan berkas menurut itu.',
        'Periksa dulu: baris baru, duplikat, dan galat ditampilkan. Duplikat dilewati; satu galat membatalkan semuanya.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Impor kandidat"
        description="Tambah banyak kandidat sekaligus dari berkas Excel atau CSV."
        :back="{ href: candidateRoutes.page, label: 'Kandidat' }"
    />

    <div class="grid items-start gap-6 lg:grid-cols-2">
        <Card data-tour="aturan">
            <CardHeader>
                <h2 class="text-base font-medium">Template dan aturan berkas</h2>
            </CardHeader>
            <CardContent class="flex flex-col gap-3 text-sm">
                <Button as-child variant="outline" size="sm" class="w-fit">
                    <a :href="candidateRoutes.importTemplate">
                        <DownloadIcon aria-hidden="true" />
                        Unduh template CSV
                    </a>
                </Button>
                <p>Baris pertama memuat nama kolom:</p>
                <ul class="flex flex-wrap gap-1.5" aria-label="Kolom berkas">
                    <li v-for="column in columns" :key="column">
                        <code class="rounded bg-muted px-1.5 py-0.5 font-mono text-xs">{{ column }}</code>
                    </li>
                </ul>
                <p class="text-muted-foreground">
                    <code class="font-mono text-xs">full_name</code> wajib, dan
                    <code class="font-mono text-xs">email</code> atau <code class="font-mono text-xs">phone</code> salah
                    satunya. <code class="font-mono text-xs">birth_date</code> ditulis YYYY-MM-DD.
                    <code class="font-mono text-xs">source</code> diisi referral, job_board, agency, walk_in,
                    career_event, internal, atau other; bila kosong dianggap other.
                </p>
                <p class="text-muted-foreground">
                    Simpan sebagai .xlsx atau .csv (UTF-8), paling besar {{ maxSize }} dan
                    {{ formatNumber(max_rows) }} baris data.
                </p>
                <p class="rounded-lg border p-3 break-words">
                    Setiap orang di berkas harus sudah menyetujui: “{{ consent.text }}”
                </p>
            </CardContent>
        </Card>

        <Card data-tour="unggah">
            <CardHeader>
                <h2 class="text-base font-medium">Berkas dan persetujuan</h2>
                <CardDescription>Diperiksa dulu; tidak ada yang disimpan sebelum Anda mengimpor.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="send(false, today)">
                    <FormField id="ci-file" v-slot="field" label="Berkas kandidat" :error="errorOf('file')" required>
                        <FilePicker
                            id="ci-file"
                            :model-value="form.file"
                            accept=".xlsx,.csv"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="
                                (file) => {
                                    changed();
                                    form.file = file;
                                }
                            "
                        />
                    </FormField>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="ci-method"
                            v-slot="field"
                            label="Cara diperoleh"
                            :error="errorOf('method')"
                            required
                        >
                            <OptionSelect
                                id="ci-method"
                                class="w-full"
                                :model-value="form.method"
                                :options="methods"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                                @update:model-value="
                                    (value) => {
                                        changed();
                                        form.method = value;
                                    }
                                "
                            />
                        </FormField>
                        <FormField
                            id="ci-obtained"
                            v-slot="field"
                            label="Tanggal persetujuan"
                            :error="errorOf('obtained_on')"
                            required
                        >
                            <DatePicker
                                id="ci-obtained"
                                :model-value="form.obtained_on"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                                @update:model-value="
                                    (value) => {
                                        changed();
                                        form.obtained_on = value;
                                    }
                                "
                            />
                        </FormField>
                    </div>
                    <Progress
                        v-if="form.progress"
                        :model-value="form.progress.percentage"
                        aria-label="Mengunggah berkas"
                    />
                    <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        <FileSearchIcon v-else aria-hidden="true" />
                        Periksa berkas
                    </Button>
                </form>
            </CardContent>
        </Card>
    </div>

    <section
        v-if="preview && !stale"
        ref="result"
        tabindex="-1"
        aria-labelledby="hasil-periksa"
        class="mt-6 flex scroll-mt-16 flex-col gap-4 outline-none"
    >
        <h2 id="hasil-periksa" class="text-base font-medium">Hasil pemeriksaan</h2>
        <div class="flex flex-wrap gap-2">
            <Badge>{{ formatNumber(preview.new) }} baris baru</Badge>
            <Badge variant="outline">{{ formatNumber(preview.duplicate) }} duplikat</Badge>
            <Badge :variant="preview.error ? 'destructive' : 'outline'">{{ formatNumber(preview.error) }} galat</Badge>
        </div>

        <Notice v-if="preview.error" tone="danger">
            Perbaiki berkas lalu periksa lagi. Selama ada galat, tidak ada yang disimpan.
        </Notice>
        <Notice v-else-if="!preview.new" tone="warning">
            Tidak ada kandidat baru di berkas ini, jadi tidak ada yang perlu diimpor.
        </Notice>
        <Button
            v-else
            type="button"
            class="w-fit"
            :disabled="form.processing"
            :aria-busy="form.processing"
            @click="send(true, today)"
        >
            <Spinner v-if="form.processing" />
            <UploadIcon v-else aria-hidden="true" />
            Impor {{ formatNumber(preview.new) }} kandidat
        </Button>

        <Card class="gap-0 py-0">
            <Table>
                <TableCaption class="sr-only">Hasil pemeriksaan per baris</TableCaption>
                <TableHeader class="bg-muted">
                    <TableRow class="hover:bg-transparent">
                        <TableHead scope="col" class="w-20 pl-4">Baris</TableHead>
                        <TableHead scope="col">Nama</TableHead>
                        <TableHead scope="col">Hasil</TableHead>
                        <TableHead scope="col" class="pr-4">Keterangan</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="(one, index) in rowsWorthSeeing(preview)" :key="index">
                        <TableCell class="pl-4 tabular-nums">
                            <template v-if="one.row > 0">{{ one.row }}</template>
                            <span v-else class="text-muted-foreground">Seluruh berkas</span>
                        </TableCell>
                        <TableCell class="max-w-48 break-words whitespace-normal">{{ one.name }}</TableCell>
                        <TableCell>
                            <Badge :variant="one.outcome === 'error' ? 'destructive' : 'outline'">
                                {{ importOutcomeLabels[one.outcome] }}
                            </Badge>
                        </TableCell>
                        <TableCell class="pr-4 whitespace-normal">
                            {{ one.message }}
                            <Link
                                v-if="one.existing_id"
                                :href="candidateRoutes.candidate(one.existing_id)"
                                class="underline underline-offset-4"
                            >
                                Buka
                            </Link>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
            <p v-if="preview.rows.length > SHOWN" class="border-t px-4 py-3 text-sm text-muted-foreground">
                Menampilkan {{ formatNumber(SHOWN) }} baris dari {{ formatNumber(preview.rows.length) }}, galat dan
                duplikat lebih dulu.
            </p>
        </Card>
    </section>
</template>
