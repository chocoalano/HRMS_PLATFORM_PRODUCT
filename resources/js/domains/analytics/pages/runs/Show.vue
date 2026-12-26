<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { DownloadIcon, FileDownIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDate, formatDateTime, formatNumber } from '@/shared/lib/format';
import { analyticsRoutes } from '../../api/routes';
import ClassificationBadge from '../../components/ClassificationBadge.vue';
import ExportDialog from '../../components/ExportDialog.vue';
import Lineage from '../../components/Lineage.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import RunStatus from '../../components/RunStatus.vue';
import { useReportRuns } from '../../composables/useReportRuns';
import { audienceLabels, datasetLabel, exportStatusLabels, formatLabels } from '../../schemas/labels';
import { canDownload, outOfScope, standing } from '../../schemas/report';
import type { Can, Export, Report, Run } from '../../types';

const props = defineProps<{
    tenant: string;
    can: Can;
    /** What the tenant decided for rows about people that are not money. */
    confidential_needs_approval: boolean;
    run: Run;
    report: Report;
    /** Not there until the server has read them. */
    exports?: Export[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('analytics.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const { status, polling } = useReportRuns(() => props.run);
const asking = ref(false);
const now = Date.now();

const reportClass = computed(() => props.report.class ?? 'sensitive');
/** A count needs only the right to look; the rows of people and money need the right to export. */
const mayExport = computed(() => reportClass.value === 'internal' || props.can.export);
const hasFile = computed(() => status.value === 'succeeded' && props.run.output_available);
const empty = computed(() => status.value === 'succeeded' && props.run.row_count === 0);
const outside = computed(() =>
    props.run.effective_scope ? outOfScope(props.run.params.filters, props.run.effective_scope).length > 0 : false,
);
const downloadable = computed(() => (props.exports ?? []).filter((one) => canDownload(one, now)));

const guide = computed(() => ({
    id: 'run-laporan',
    tour: [
        {
            target: 'status',
            title: 'Status run',
            text: 'Berubah sendiri sampai run selesai, gagal, atau berkasnya kedaluwarsa.',
        },
        {
            target: 'ringkasan',
            title: 'Ringkasan',
            text: 'Periode, jumlah baris, dan lingkup yang dipakai saat membaca.',
        },
        {
            target: 'garis-sumber',
            title: 'Garis sumber',
            text: 'Dari mana angkanya, supaya dua run yang berbeda bisa ditelusuri sebabnya.',
        },
        { target: 'ekspor', title: 'Ekspor', text: 'Ajukan berkas run ini dan unduh setelah disetujui.' },
    ],
    steps: [
        'Tunggu sampai status berubah menjadi Selesai; halaman memeriksanya sendiri.',
        'Periksa ringkasan dan garis sumber sebelum memakai angkanya.',
        !hasFile.value
            ? 'Berkas bisa diekspor setelah run selesai dan selama belum melewati masa simpannya.'
            : mayExport.value
              ? 'Ajukan ekspor bila perlu berkas. Kelasnya menentukan apakah tujuan dan persetujuan diminta; berkas bisa diunduh satu kali.'
              : 'Berkas laporan ini hanya bisa diekspor oleh pemegang izin ekspor analytics.',
    ],
}));
</script>

<template>
    <PageHeader
        title="Run laporan"
        :description="`${report.name} · Versi ${run.version} · ${datasetLabel(run.dataset)}`"
        :back="{ href: analyticsRoutes.report(report.id), label: report.name }"
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin melihat laporan khusus di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.export || problems.purpose" tone="danger">{{
            problems.export ?? problems.purpose
        }}</Notice>

        <Card data-tour="status">
            <CardHeader>
                <h2 class="text-base font-medium">Status</h2>
                <CardDescription v-if="polling">
                    Status diperbarui sendiri selama run belum selesai. Anda boleh meninggalkan halaman ini.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <RunStatus :status="status" :polling="polling" />
                <Notice v-if="status === 'failed'" tone="danger" title="Run gagal">
                    {{ run.error ?? 'Run gagal dijalankan.' }} Sebutkan ID run ini kepada admin:
                    <span class="font-mono break-all">{{ run.id }}</span>
                </Notice>
                <Notice v-else-if="status === 'expired'" tone="info">
                    Berkas run ini sudah dihapus karena melewati masa simpan. Catatan run dan jejak auditnya tetap ada.
                </Notice>
            </CardContent>
        </Card>

        <Card data-tour="ringkasan">
            <CardHeader>
                <h2 class="text-base font-medium">Ringkasan</h2>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <dl class="grid gap-x-6 gap-y-3 text-sm sm:grid-cols-2">
                    <div>
                        <dt class="text-muted-foreground">Diminta</dt>
                        <dd class="font-medium">{{ formatDateTime(run.created_at) }}</dd>
                    </div>
                    <div v-if="run.params.period">
                        <dt class="text-muted-foreground">Periode</dt>
                        <dd class="font-medium">
                            {{ formatDate(run.params.period.from) }} sampai {{ formatDate(run.params.period.to) }}
                        </dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Baris</dt>
                        <dd class="font-medium">{{ run.row_count === null ? '-' : formatNumber(run.row_count) }}</dd>
                    </div>
                    <div v-if="run.output_expires_at && hasFile">
                        <dt class="text-muted-foreground">Berkas disimpan sampai</dt>
                        <dd class="font-medium">{{ formatDateTime(run.output_expires_at) }}</dd>
                    </div>
                    <div v-if="run.effective_scope">
                        <dt class="text-muted-foreground">Dibaca lewat tampilan</dt>
                        <dd class="font-medium">
                            {{ audienceLabels[run.effective_scope.audience] ?? run.effective_scope.audience }}
                        </dd>
                    </div>
                </dl>
                <Notice v-if="empty" tone="info" title="Tidak ada baris">
                    Tidak ada data dalam lingkup Anda yang cocok dengan periode dan filter run ini.
                    <template v-if="outside">
                        Filter cabang pada run ini di luar lingkup Anda, jadi hasilnya kosong dan tampilan Anda tidak
                        melebar.
                    </template>
                </Notice>
            </CardContent>
        </Card>

        <Card data-tour="garis-sumber">
            <CardHeader>
                <h2 class="text-base font-medium">Garis sumber</h2>
                <CardDescription>Dari mana angka run ini berasal.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="run.lineage === null && run.effective_scope === null" class="text-sm text-muted-foreground">
                    Garis sumber dicatat saat run selesai.
                </p>
                <Lineage v-else :lineage="run.lineage" :scope="run.effective_scope" />
            </CardContent>
        </Card>

        <Card data-tour="ekspor">
            <CardHeader>
                <div class="flex flex-wrap items-center gap-2">
                    <h2 class="text-base font-medium">Ekspor berkas</h2>
                    <ClassificationBadge :value="reportClass" />
                </div>
                <CardDescription>
                    Berkas diberi watermark dan hanya bisa diunduh sekali oleh Anda, selama izinnya berlaku.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <p v-if="!hasFile" class="text-sm text-muted-foreground">
                    Berkas tersedia setelah run selesai dan sebelum melewati masa simpannya.
                </p>
                <template v-else>
                    <Notice v-if="!mayExport" tone="warning">
                        Anda tidak punya izin mengekspor berkas ini. Minta pengelola akses memberi Anda izin ekspor
                        analytics.
                    </Notice>
                    <LoadingRows v-if="exports === undefined" :rows="1" label="Memuat permintaan ekspor" />
                    <ul v-else-if="exports.length" class="flex flex-col gap-1 text-sm">
                        <li v-for="one in exports" :key="one.id" class="flex flex-wrap items-center gap-2">
                            <span>{{ exportStatusLabels[standing(one, now)] }}</span>
                            <span class="text-muted-foreground">{{ formatLabels[one.format] }}</span>
                            <Button v-if="canDownload(one, now)" as-child size="sm" variant="outline">
                                <a :href="analyticsRoutes.file(run.id, one.id)">
                                    <DownloadIcon aria-hidden="true" />
                                    Unduh
                                </a>
                            </Button>
                        </li>
                    </ul>
                    <div v-if="mayExport">
                        <Button @click="asking = true">
                            <FileDownIcon aria-hidden="true" />
                            Ekspor berkas
                        </Button>
                    </div>
                </template>
            </CardContent>
        </Card>
    </div>

    <ExportDialog
        v-if="allowed && hasFile"
        v-model:open="asking"
        :tenant="tenant"
        :run-id="run.id"
        :report-class="reportClass"
        :needs-approval-when-confidential="confidential_needs_approval"
        :can="can"
        :exports="exports ?? []"
        :errors="problems"
    />
</template>
