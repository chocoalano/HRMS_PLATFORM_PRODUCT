<script setup lang="ts">
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Progress } from '@/shared/components/ui/progress';
import { employeeRoutes } from '../../api/routes';
import { router, useForm, usePage } from '@inertiajs/vue3';
import { DownloadIcon, UploadIcon } from '@lucide/vue';
import { computed, nextTick, onMounted, ref, watch } from 'vue';

import { formatNumber } from '@/shared/lib/format';
import ImportHistory from '../../components/ImportHistory.vue';
import type { ImportRun } from '../../types';
import FormField from '@/shared/components/layout/FormField.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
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

/** A problem in the file. Row 0 is the whole file; column `file` is no single column. */
type RowError = {
    row: number;
    column: string;
    message: string;
};

const props = defineProps<{
    tenant: string;
    columns: string[];
    max_rows: number;
    max_bytes: number;
    row_errors: RowError[];
    total_errors: number;
    runs: ImportRun[];
}>();

const ADDRESS = employeeRoutes.newImport;

const page = usePage();

// A rejected file is answered at the upload's address, which cannot be opened again: a refresh
// there would fail. Put the import page's own address back without asking the server.
function keepAddress() {
    if (page.url.split(/[?#]/)[0] !== ADDRESS) {
        router.replace({ url: ADDRESS, preserveState: true, preserveScroll: true });
    }
}
onMounted(keepAddress);
watch(() => page.url, keepAddress);

const maxSize = `${formatNumber(props.max_bytes / (1024 * 1024), { maximumFractionDigits: 1 })} MB`;

const form = useForm({ tenant: props.tenant, file: null as File | null });

function pick(file: File | null) {
    form.file = file;
    form.clearErrors('file');
}

function submit() {
    // The server refuses it too, but only after the whole file has been sent.
    if (form.file && form.file.size > props.max_bytes) {
        form.setError('file', `Ukuran file paling besar ${maxSize}.`);

        return;
    }
    form.post(employeeRoutes.imports, { forceFormData: true, preserveScroll: true });
}

// The server sends up to 10,000 problems; the table lists the first of them and the file holds all.
const SHOWN = 100;
const shown = computed(() => props.row_errors.slice(0, SHOWN));

/** A quoted CSV cell. One a spreadsheet would run as a formula is turned into text first. */
function csvCell(value: string | number): string {
    const text = String(value);
    const safe = /^[=+\-@\t\r]/.test(text) ? `'${text}` : text;

    return `"${safe.replaceAll('"', '""')}"`;
}

function downloadProblems() {
    const rows = props.row_errors.map((problem) => [
        problem.row > 0 ? problem.row : 'Seluruh file',
        problem.column === 'file' ? 'Seluruh file' : problem.column,
        problem.message,
    ]);
    const lines = [['baris', 'kolom', 'masalah'], ...rows].map((cells) => cells.map(csvCell).join(','));
    // The byte order mark makes Excel read the file as UTF-8.
    const bom = String.fromCharCode(0xfeff);
    const file = new Blob([bom, `${lines.join('\r\n')}\r\n`], { type: 'text/csv;charset=utf-8' });

    const url = URL.createObjectURL(file);
    const link = document.createElement('a');
    link.href = url;
    link.download = 'masalah-impor-karyawan.csv';
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
}

const problems = ref<HTMLElement | null>(null);

watch(
    () => props.row_errors,
    (errors) => {
        if (errors.length > 0) {
            void nextTick(() => problems.value?.focus());
        }
    },
    { immediate: true },
);

const guide = {
    id: 'impor',
    tour: [
        {
            target: 'template',
            title: 'Mulai dari template',
            text: 'Unduh template, isi di aplikasi lembar kerja, dan ikuti aturan kolomnya.',
        },
        {
            target: 'unggah',
            title: 'Unggah file',
            text: 'Pilih file .xlsx atau .csv. Semua baris diperiksa sebelum ada yang disimpan.',
        },
    ],
    steps: [
        'Unduh template, isi satu baris untuk tiap karyawan, lalu unggah filenya.',
        'Semua baris diperiksa dulu. Bila ada yang salah, tidak ada yang disimpan dan masalahnya bisa diunduh.',
        'Nomor karyawan yang sudah ada memperbarui karyawan itu, bukan membuat yang baru.',
    ],
};
</script>

<template>
    <PageHeader
        title="Impor karyawan"
        :guide="guide"
        description="Tambah dan perbarui banyak karyawan sekaligus dari file Excel atau CSV."
        :back="{ href: employeeRoutes.list, label: 'Karyawan' }"
    />

    <div class="grid items-start gap-6 lg:grid-cols-2">
        <Card data-tour="template">
            <CardHeader>
                <h2 class="text-base font-medium">Template dan aturan file</h2>
            </CardHeader>
            <CardContent>
                <ol class="flex list-decimal flex-col gap-4 pl-5 text-sm marker:text-muted-foreground">
                    <li class="pl-1">
                        <p>Unduh template, lalu buka dengan Excel atau aplikasi lembar kerja lain.</p>
                        <Button as-child variant="outline" size="sm" class="mt-2">
                            <a :href="employeeRoutes.importTemplate">
                                <DownloadIcon aria-hidden="true" />
                                Unduh template CSV
                            </a>
                        </Button>
                    </li>
                    <li class="pl-1">
                        <p>Isi satu baris untuk tiap karyawan. Baris pertama memuat nama kolom:</p>
                        <ul class="mt-2 flex flex-wrap gap-1.5" aria-label="Kolom file">
                            <li v-for="column in columns" :key="column">
                                <code class="rounded bg-muted px-1.5 py-0.5 font-mono text-xs">{{ column }}</code>
                            </li>
                        </ul>
                        <p class="mt-2 text-muted-foreground">
                            Tanggal ditulis YYYY-MM-DD. <code class="font-mono text-xs">gender</code> diisi male atau
                            female. <code class="font-mono text-xs">status</code> diisi active, inactive, terminated,
                            resigned, atau incoming (belum mulai, dengan tanggal masuk hari ini atau sesudahnya); bila
                            kosong, dianggap active. Kolom <code class="font-mono text-xs">employment_type</code> (boleh
                            tidak ada) diisi permanent, contract, probation, intern, atau freelance, dan
                            <code class="font-mono text-xs">contract_end</code> wajib untuk contract, probation, dan
                            intern.
                        </p>
                    </li>
                    <li class="pl-1">
                        <p>
                            Simpan sebagai .xlsx atau .csv (UTF-8), paling besar {{ maxSize }} dan
                            {{ formatNumber(max_rows) }} baris data.
                        </p>
                    </li>
                    <li class="pl-1">
                        <p>Pilih filenya di kotak Unggah file, lalu tekan Impor karyawan.</p>
                        <p class="mt-2 text-muted-foreground">
                            Nomor karyawan yang sudah ada memperbarui karyawan itu, dan sel yang kosong ikut
                            mengosongkan datanya. Bila satu baris saja salah, tidak ada yang disimpan.
                        </p>
                    </li>
                </ol>
            </CardContent>
        </Card>

        <Card data-tour="unggah">
            <CardHeader>
                <h2 class="text-base font-medium">Unggah file</h2>
                <CardDescription>Semua baris diperiksa dulu sebelum ada yang disimpan.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="submit">
                    <FormField id="file" v-slot="field" label="Berkas karyawan" :error="form.errors.file">
                        <FilePicker
                            id="file"
                            :model-value="form.file"
                            accept=".xlsx,.csv"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="pick"
                        />
                    </FormField>
                    <Progress
                        v-if="form.progress"
                        :model-value="form.progress.percentage"
                        aria-label="Mengunggah file"
                    />
                    <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        <UploadIcon v-else aria-hidden="true" />
                        {{ form.processing ? 'Mengimpor…' : 'Impor karyawan' }}
                    </Button>
                </form>
            </CardContent>
        </Card>
    </div>

    <section
        v-if="total_errors > 0"
        ref="problems"
        tabindex="-1"
        aria-labelledby="masalah-file"
        class="mt-6 flex scroll-mt-16 flex-col gap-4 outline-none"
    >
        <Notice tone="danger">
            <template #title>
                <h2 id="masalah-file">Berkas tidak diimpor</h2>
            </template>
            Ada {{ formatNumber(total_errors) }} masalah di file ini, jadi tidak ada data yang disimpan. Perbaiki
            semuanya di file, lalu unggah lagi.
        </Notice>

        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
            <Button type="button" variant="outline" size="sm" @click="downloadProblems">
                <DownloadIcon aria-hidden="true" />
                Unduh daftar masalah (CSV)
            </Button>
            <p v-if="total_errors > row_errors.length" class="text-sm text-muted-foreground">
                Daftar yang diunduh memuat {{ formatNumber(row_errors.length) }} masalah pertama.
            </p>
        </div>

        <Card class="gap-0 py-0">
            <Table>
                <TableCaption class="sr-only">Masalah di file, per baris</TableCaption>
                <TableHeader class="bg-muted">
                    <TableRow class="hover:bg-transparent">
                        <TableHead scope="col" class="w-24 pl-4">Baris</TableHead>
                        <TableHead scope="col" class="w-48">Kolom</TableHead>
                        <TableHead scope="col" class="pr-4">Masalah</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="(problem, index) in shown" :key="index">
                        <TableCell class="pl-4 tabular-nums">
                            <template v-if="problem.row > 0">{{ problem.row }}</template>
                            <span v-else class="text-muted-foreground">Seluruh file</span>
                        </TableCell>
                        <TableCell>
                            <code v-if="problem.column !== 'file'" class="font-mono text-xs">{{ problem.column }}</code>
                            <span v-else class="text-muted-foreground">Seluruh file</span>
                        </TableCell>
                        <TableCell class="pr-4 whitespace-normal">{{ problem.message }}</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
            <p v-if="total_errors > shown.length" class="border-t px-4 py-3 text-sm text-muted-foreground">
                Menampilkan {{ formatNumber(shown.length) }} masalah pertama dari {{ formatNumber(total_errors) }}.
                Unduh daftar masalah untuk melihat lebih banyak.
            </p>
        </Card>
    </section>

    <ImportHistory class="mt-6" :runs="runs" />
</template>
