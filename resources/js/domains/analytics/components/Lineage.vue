<script setup lang="ts">
import { formatDate, formatDateTime, formatNumber } from '@/shared/lib/format';
import { audienceLabels, certificationLabels, datasetLabel } from '../schemas/labels';
import type { EffectiveScope, LineageData } from '../types';

/** Where a run's figures came from, so that two runs that differ can be traced to why. */
defineProps<{ lineage: LineageData | null; scope: EffectiveScope | null }>();
</script>

<template>
    <dl class="grid gap-x-6 gap-y-3 text-sm sm:grid-cols-2">
        <template v-if="lineage">
            <div>
                <dt class="text-muted-foreground">Dataset</dt>
                <dd class="font-medium">{{ datasetLabel(lineage.dataset) }}</dd>
            </div>
            <div>
                <dt class="text-muted-foreground">Versi laporan</dt>
                <dd class="font-medium">{{ lineage.report_version }}</dd>
            </div>
            <div>
                <dt class="text-muted-foreground">Periode</dt>
                <dd class="font-medium">
                    {{ formatDate(lineage.period.from) }} sampai {{ formatDate(lineage.period.to) }}
                </dd>
            </div>
            <div>
                <dt class="text-muted-foreground">Data dibaca pada</dt>
                <dd class="font-medium">{{ formatDateTime(lineage.as_of) }}</dd>
            </div>
            <div>
                <dt class="text-muted-foreground">Baris terbaca</dt>
                <dd class="font-medium">{{ formatNumber(lineage.rows_read) }}</dd>
            </div>
            <div>
                <dt class="text-muted-foreground">Status sertifikasi</dt>
                <dd class="font-medium">{{ certificationLabels[lineage.certification] ?? lineage.certification }}</dd>
            </div>
            <div v-if="lineage.metric_versions.length" class="sm:col-span-2">
                <dt class="text-muted-foreground">Versi rumus metrik pada dataset ini</dt>
                <dd class="font-medium">
                    {{ lineage.metric_versions.map((one) => `${one.metric} (v${one.version})`).join(', ') }}
                </dd>
            </div>
            <div v-if="lineage.snapshots.length" class="sm:col-span-2">
                <dt class="text-muted-foreground">Snapshot payroll</dt>
                <dd class="font-medium">{{ lineage.snapshots.length }} snapshot terkunci</dd>
            </div>
        </template>
        <div v-if="scope" class="sm:col-span-2">
            <dt class="text-muted-foreground">Lingkup tampilan saat dibaca</dt>
            <dd class="font-medium">
                {{ audienceLabels[scope.audience] ?? scope.audience
                }}<template v-if="scope.people !== null">, {{ formatNumber(scope.people) }} orang</template>
            </dd>
        </div>
    </dl>
</template>
