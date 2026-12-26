<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { ArchiveIcon, EyeIcon, PencilIcon, PlayIcon, Share2Icon, UsersRoundIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/shared/components/ui/sheet';
import { Spinner } from '@/shared/components/ui/spinner';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDateTime, formatNumber } from '@/shared/lib/format';
import { analyticsRoutes } from '../../api/routes';
import ClassificationBadge from '../../components/ClassificationBadge.vue';
import FilterEditor from '../../components/FilterEditor.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import ReportBuilder from '../../components/ReportBuilder.vue';
import RunStatus from '../../components/RunStatus.vue';
import { useArchive, useReportForm, useRunForm, useShare } from '../../composables/useReports';
import { aggregateLabels, audienceLabels, columnLabel, datasetLabel, fieldLabel } from '../../schemas/labels';
import { cellText, columnsOf, filterText, kindsOfColumns, outOfScope } from '../../schemas/report';
import type { Can, Dataset, Preview, Reach, Report, Run } from '../../types';

const props = defineProps<{
    tenant: string;
    can: Can;
    report: Report;
    datasets: Dataset[];
    reach: Reach;
    /** Not there until the server has read them. */
    runs?: Run[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('analytics.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
/** The first rows of the last preview, which the server hands over once. */
const preview = computed(() => (page.flash.report_preview ?? null) as Preview | null);

const dataset = computed(() => props.datasets.find((one) => one.key === props.report.spec.dataset));
const offered = computed(() => dataset.value?.fields ?? []);
const classOf = (name: string) => offered.value.find((field) => field.name === name)?.class;
const columns = computed(() => columnsOf(props.report.spec));
const kinds = computed(() => kindsOfColumns(props.report.spec, props.datasets));
const live = computed(() => !props.report.archived);
/** A shared report is changed only by its owner while the owner may still manage analytics. */
const editable = computed(() => props.report.visibility === 'private' || props.can.manage);

const { period, filters, form: asking, preview: ask, run: start } = useRunForm(props.tenant, props.report.id);
const outside = computed(() => outOfScope(filters.value, props.reach).length > 0);
const editing = ref(false);
const archiving = ref(false);
const { form: saving, save } = useReportForm(props.tenant, props.report.id);
const { form: sharing, share } = useShare(props.tenant, props.report.id);
const { form: archived, archive } = useArchive(props.tenant, props.report.id);

const guide = computed(() => ({
    id: 'laporan-khusus-detail',
    tour: [
        { target: 'susunan', title: 'Susunan laporan', text: 'Bidang, filter, dan kelas kerahasiaan laporan ini.' },
        ...(live.value
            ? [
                  {
                      target: 'jalankan',
                      title: 'Jalankan',
                      text: 'Pilih periode, lihat pratinjau 50 baris, atau jalankan sampai selesai.',
                  },
              ]
            : []),
        { target: 'riwayat', title: 'Riwayat run', text: 'Run yang Anda minta untuk laporan ini.' },
    ],
    steps: [
        ...(live.value
            ? [
                  'Pilih periode dan, bila perlu, persempit dengan filter. Filter tidak pernah memperluas data yang boleh Anda lihat.',
                  'Pratinjau memperlihatkan 50 baris pertama sekarang juga. Jalankan membuat berkas dan hasilnya diikuti di halaman run.',
              ]
            : ['Laporan ini sudah diarsipkan; Anda hanya bisa membaca susunan dan riwayat run-nya.']),
        'Buka sebuah run dari riwayat untuk melihat statusnya dan mengekspor berkasnya.',
        ...(props.report.mine && live.value && editable.value
            ? ['Ubah susunan menyimpan versi baru; versi lama dan run-nya tidak berubah.']
            : []),
    ],
}));
</script>

<template>
    <PageHeader
        :title="report.name"
        :description="`${datasetLabel(report.spec.dataset)} · Versi ${report.version}`"
        :back="{ href: analyticsRoutes.reports, label: 'Laporan khusus' }"
        :guide="guide"
    >
        <template v-if="allowed && report.mine && live" #actions>
            <Button v-if="editable" variant="outline" @click="editing = true">
                <PencilIcon aria-hidden="true" />
                Ubah susunan
            </Button>
            <Button variant="outline" @click="archiving = true">
                <ArchiveIcon aria-hidden="true" />
                Arsipkan
            </Button>
        </template>
    </PageHeader>

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin melihat laporan khusus di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="report.archived" tone="info">Laporan ini sudah diarsipkan dan tidak bisa dijalankan lagi.</Notice>
        <Notice v-if="problems.filters || problems.report || problems.visibility" tone="danger">
            {{ problems.filters ?? problems.report ?? problems.visibility }}
        </Notice>

        <Card data-tour="susunan">
            <CardHeader>
                <div class="flex flex-wrap items-center gap-2">
                    <h2 class="text-base font-medium">Susunan</h2>
                    <ClassificationBadge v-if="report.class" :value="report.class" />
                    <Badge :variant="report.visibility === 'shared' ? 'default' : 'secondary'">
                        <UsersRoundIcon v-if="report.visibility === 'shared'" aria-hidden="true" />
                        {{ report.visibility === 'shared' ? 'Dibagikan' : 'Pribadi' }}
                    </Badge>
                </div>
                <CardDescription
                    >Versi {{ report.version }}. Run memakai versi yang berlaku saat diminta.</CardDescription
                >
            </CardHeader>
            <CardContent class="flex flex-col gap-4 text-sm">
                <div v-if="report.spec.fields.length">
                    <p class="mb-2 text-muted-foreground">Kolom</p>
                    <ul class="flex flex-wrap gap-2">
                        <li v-for="name in report.spec.fields" :key="name">
                            <Badge variant="outline" class="gap-1">
                                {{ fieldLabel(name) }}
                                <ClassificationBadge v-if="classOf(name)" :value="classOf(name)!" />
                            </Badge>
                        </li>
                    </ul>
                </div>
                <div v-if="report.spec.group_by.length">
                    <p class="mb-1 text-muted-foreground">Dikelompokkan menurut</p>
                    <p>{{ report.spec.group_by.map(fieldLabel).join(', ') }}</p>
                </div>
                <div v-if="report.spec.aggregates.length">
                    <p class="mb-1 text-muted-foreground">Dihitung</p>
                    <p>
                        {{
                            report.spec.aggregates
                                .map(
                                    (one) =>
                                        `${aggregateLabels[one.function]}${one.field ? ' ' + fieldLabel(one.field) : ''}`,
                                )
                                .join(', ')
                        }}
                    </p>
                </div>
                <div v-if="report.spec.filters.length">
                    <p class="mb-1 text-muted-foreground">Filter</p>
                    <ul class="list-inside list-disc">
                        <li v-for="(one, at) in report.spec.filters" :key="at">{{ filterText(one) }}</li>
                    </ul>
                </div>
                <div v-if="report.spec.order_by.length">
                    <p class="mb-1 text-muted-foreground">Urutan</p>
                    <p>
                        {{
                            report.spec.order_by
                                .map(
                                    (one) =>
                                        `${columnLabel(one.field)} ${one.direction === 'desc' ? '(turun)' : '(naik)'}`,
                                )
                                .join(', ')
                        }}
                    </p>
                </div>
                <p v-if="report.spec.retain_days" class="text-muted-foreground">
                    Berkas run disimpan {{ report.spec.retain_days }} hari.
                </p>
                <div v-if="report.mine && live" class="flex flex-wrap items-center gap-3 border-t pt-4">
                    <template v-if="can.manage">
                        <Button
                            v-if="report.visibility === 'private'"
                            variant="outline"
                            size="sm"
                            :disabled="sharing.processing"
                            @click="share('shared')"
                        >
                            <Share2Icon aria-hidden="true" />
                            Bagikan ke semua pemegang izin analytics
                        </Button>
                        <Button
                            v-else
                            variant="outline"
                            size="sm"
                            :disabled="sharing.processing"
                            @click="share('private')"
                        >
                            Jadikan pribadi
                        </Button>
                    </template>
                    <Button
                        v-else-if="report.visibility === 'shared'"
                        variant="outline"
                        size="sm"
                        :disabled="sharing.processing"
                        @click="share('private')"
                    >
                        Jadikan pribadi
                    </Button>
                    <p v-else class="text-muted-foreground">Membagikan laporan butuh izin mengelola analytics.</p>
                </div>
            </CardContent>
        </Card>

        <Card v-if="live" data-tour="jalankan">
            <CardHeader>
                <h2 class="text-base font-medium">Jalankan laporan</h2>
                <CardDescription>
                    Dibaca lewat tampilan Anda: {{ audienceLabels[reach.audience] ?? reach.audience }}.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField id="run-from" label="Dari tanggal" :error="problems.period">
                        <DatePicker id="run-from" v-model="period.from" />
                    </FormField>
                    <FormField id="run-to" label="Sampai tanggal">
                        <DatePicker id="run-to" v-model="period.to" />
                    </FormField>
                </div>
                <div class="flex flex-col gap-2">
                    <p class="text-sm font-medium">Persempit dengan filter</p>
                    <FilterEditor v-model="filters" :fields="offered" :reach="reach" id-prefix="run-filter" />
                </div>
                <FormField id="run-purpose" v-slot="field" label="Keperluan (opsional)" :error="problems.purpose">
                    <Input
                        id="run-purpose"
                        v-model="asking.purpose"
                        maxlength="200"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-wrap gap-2">
                    <Button variant="outline" :disabled="asking.processing" :aria-busy="asking.processing" @click="ask">
                        <Spinner v-if="asking.processing" />
                        <EyeIcon v-else aria-hidden="true" />
                        Pratinjau
                    </Button>
                    <Button :disabled="asking.processing" @click="start">
                        <PlayIcon aria-hidden="true" />
                        Jalankan laporan
                    </Button>
                </div>
            </CardContent>
        </Card>

        <Card v-if="preview" data-tour="pratinjau">
            <CardHeader>
                <h2 class="text-base font-medium">Pratinjau</h2>
                <CardDescription>
                    {{ formatNumber(preview.rows.length) }} dari {{ formatNumber(preview.total) }} baris. Pratinjau
                    tidak membuat berkas dan tidak bisa diekspor.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <p v-if="preview.effective_scope" class="text-sm text-muted-foreground">
                    Dibaca lewat tampilan:
                    {{ audienceLabels[preview.effective_scope.audience] ?? preview.effective_scope.audience }}.
                </p>
                <Notice v-if="outside" tone="warning">
                    Filter cabang yang Anda pilih di luar lingkup Anda, jadi hasilnya kosong.
                </Notice>
                <Empty v-if="preview.rows.length === 0">
                    <EmptyHeader>
                        <EmptyTitle>Tidak ada baris</EmptyTitle>
                        <EmptyDescription
                            >Tidak ada data dalam lingkup Anda yang cocok dengan periode dan filter
                            ini.</EmptyDescription
                        >
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead v-for="column in preview.columns" :key="column">{{
                                columnLabel(column)
                            }}</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="(row, at) in preview.rows" :key="at">
                            <TableCell v-for="(cell, column) in row" :key="column">
                                {{ cellText(cell, preview.columns[column]!, kinds) }}
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card data-tour="riwayat">
            <CardHeader>
                <h2 class="text-base font-medium">Riwayat run</h2>
                <CardDescription>Run yang Anda minta untuk laporan ini, yang terbaru di atas.</CardDescription>
            </CardHeader>
            <CardContent>
                <LoadingRows v-if="runs === undefined" label="Memuat riwayat run" />
                <Empty v-else-if="runs.length === 0">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><PlayIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada run</EmptyTitle>
                        <EmptyDescription>Run yang Anda jalankan dari laporan ini tampil di sini.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Diminta</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead class="text-right">Baris</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in runs" :key="one.id">
                            <TableCell>
                                <Link :href="analyticsRoutes.run(one.id)" class="underline-offset-4 hover:underline">
                                    {{ formatDateTime(one.created_at) }}
                                </Link>
                            </TableCell>
                            <TableCell><RunStatus :status="one.status" :error="one.error" /></TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ one.row_count === null ? '-' : formatNumber(one.row_count) }}
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>

    <Sheet v-model:open="editing">
        <SheetContent class="w-full overflow-y-auto sm:max-w-2xl">
            <SheetHeader>
                <SheetTitle>Ubah susunan</SheetTitle>
                <SheetDescription>
                    Menyimpan membuat versi baru. Versi sebelumnya dan run-nya tidak berubah.
                </SheetDescription>
            </SheetHeader>
            <div class="px-4 pb-6">
                <ReportBuilder
                    :datasets="datasets"
                    :reach="reach"
                    :initial="{ name: report.name, spec: report.spec }"
                    :errors="saving.errors as Record<string, string | undefined>"
                    :processing="saving.processing"
                    submit-label="Simpan versi baru"
                    @submit="(payload) => save(payload, () => (editing = false))"
                />
            </div>
        </SheetContent>
    </Sheet>

    <ConfirmDialog
        v-model:open="archiving"
        title="Arsipkan laporan ini?"
        description="Laporan yang diarsipkan tidak bisa dijalankan atau diubah lagi. Run dan jejak auditnya tetap ada."
        confirm-label="Arsipkan"
        destructive
        :processing="archived.processing"
        @confirm="archive(() => (archiving = false))"
    />
</template>
