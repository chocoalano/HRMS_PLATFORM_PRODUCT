<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { ChartColumnIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { performanceRoutes } from '../../api/performance';
import DistributionList from '../../components/DistributionList.vue';
import ReportSection from '../../components/ReportSection.vue';
import { boxName, cycleStatusLabels, number, relationLabels, score, shortPercent } from '../../schemas/performance';
import type { ActionAgeing, Cycle, CycleOption, Reports } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    company: boolean;
    has_audience: boolean;
    cycles: CycleOption[];
    cycle: Cycle | null;
    reports: Reports | null;
    actions: ActionAgeing[];
}>();

const choices = computed(() => props.cycles.map((one) => ({ value: String(one.id), label: one.name })));
const choose = (cycle: string) => router.get(performanceRoutes.reportsCycle(Number(cycle)));
const file = (section: string) => performanceRoutes.reportFile(section, props.cycle?.id);
const department = (name: string | null) => name ?? 'Tanpa departemen';

const guide = {
    id: 'performance-reports',
    tour: [
        { target: 'laporan', title: 'Laporan', text: 'Tiap bagian bisa diunduh sebagai CSV.' },
        { target: 'tindak-lanjut', title: 'Tindak lanjut', text: 'Umur action item dari 1-on-1, tanpa isinya.' },
    ],
    steps: [
        'Pilih siklusnya.',
        'Skor baru muncul sesudah waktunya; sebelum itu hanya kelengkapan.',
        'Tekan CSV untuk mengunduh bagian itu. Setiap unduhan dicatat.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Laporan kinerja"
        :description="company ? 'Seluruh perusahaan.' : 'Tim Anda hari ini.'"
    />

    <Empty v-if="!has_audience" data-tour="laporan">
        <EmptyHeader>
            <EmptyMedia variant="icon"><ChartColumnIcon /></EmptyMedia>
            <EmptyTitle>Belum ada yang bisa dilaporkan</EmptyTitle>
            <EmptyDescription
                >Laporan tim muncul bila struktur pelaporan menunjuk Anda sebagai atasan.</EmptyDescription
            >
        </EmptyHeader>
    </Empty>

    <div v-else class="flex min-w-0 flex-col gap-6">
        <div v-if="cycle" class="flex flex-wrap items-center gap-3">
            <OptionSelect
                v-if="cycles.length > 1"
                :model-value="String(cycle.id)"
                :options="choices"
                class="w-full sm:w-72"
                aria-label="Pilih siklus"
                @update:model-value="choose"
            />
            <span v-else class="font-medium break-words">{{ cycle.name }}</span>
            <Badge variant="outline">{{ cycleStatusLabels[cycle.status] }}</Badge>
        </div>
        <Notice v-else>Belum ada siklus yang dibuka.</Notice>

        <div v-if="reports" data-tour="laporan" class="flex min-w-0 flex-col gap-6">
            <ReportSection title="Penyelesaian target" :file="file('goals')" :empty="!reports.goals.length">
                <ul class="divide-y">
                    <li v-for="one in reports.goals" :key="one.department ?? ''" class="flex flex-col py-2">
                        <span class="font-medium break-words">{{ department(one.department) }}</span>
                        <span class="text-sm text-muted-foreground">
                            {{ one.approved }} dari {{ one.participants }} target disetujui · {{ one.with_goals }} punya
                            target · capaian rata-rata {{ one.progress ? shortPercent(one.progress) : 'belum ada' }}
                        </span>
                    </li>
                </ul>
            </ReportSection>

            <ReportSection v-if="reports.reviews.length" title="Penyelesaian penilaian" :file="file('reviews')">
                <ul class="divide-y">
                    <li v-for="one in reports.reviews" :key="one.department ?? ''" class="flex flex-col py-2">
                        <span class="font-medium break-words">{{ department(one.department) }}</span>
                        <span class="text-sm text-muted-foreground">
                            Diri {{ one.self_sent }}/{{ one.self_asked }} · atasan {{ one.manager_sent }}/{{
                                one.manager_asked
                            }}
                            · diakui {{ one.acknowledged }}/{{ one.participants }}
                        </span>
                    </li>
                </ul>
            </ReportSection>

            <ReportSection v-if="reports.responses" title="Tingkat respons 360" :file="file('responses')">
                <ul class="divide-y">
                    <li v-for="one in reports.responses" :key="one.relation" class="flex justify-between gap-2 py-2">
                        <span>{{ relationLabels[one.relation] }}</span>
                        <span class="text-sm text-muted-foreground">
                            {{ one.sent }}/{{ one.asked }}
                            <template v-if="one.rate"> · {{ shortPercent(one.rate) }}</template>
                        </span>
                    </li>
                </ul>
            </ReportSection>

            <ReportSection v-if="reports.distribution" title="Sebaran skor" :file="file('distribution')">
                <DistributionList :rows="reports.distribution" />
            </ReportSection>

            <ReportSection
                v-if="reports.gaps"
                title="Selisih antar penilai atasan"
                :file="file('gaps')"
                :empty="!reports.gaps.length"
            >
                <ul class="divide-y">
                    <li v-for="one in reports.gaps" :key="one.manager_employee_id" class="flex flex-col py-2">
                        <span class="font-medium break-words">{{ one.name }}</span>
                        <span class="text-sm text-muted-foreground">
                            {{ one.rated }} bawahan · rata-rata {{ number(one.average) }} · dari rata-rata perusahaan
                            {{ number(one.from_company) }}
                            <template v-if="one.self_gap">
                                · nilai diri dikurangi atasan {{ number(one.self_gap) }}</template
                            >
                        </span>
                    </li>
                </ul>
            </ReportSection>

            <ReportSection
                v-if="reports.results"
                title="Hasil per orang"
                :file="file('results')"
                :empty="!reports.results.length"
            >
                <ul class="divide-y">
                    <li
                        v-for="one in reports.results"
                        :key="one.employee_id"
                        class="flex flex-wrap justify-between gap-2 py-2"
                    >
                        <span class="min-w-0 break-words">{{ one.name }}</span>
                        <span class="text-sm text-muted-foreground">
                            Akhir {{ score(one.final_score) }} · {{ boxName(one.box_number) }}
                        </span>
                    </li>
                </ul>
            </ReportSection>
        </div>

        <div data-tour="tindak-lanjut">
            <ReportSection
                title="Umur action item"
                :file="performanceRoutes.reportFile('actions')"
                :empty="!actions.length"
            >
                <ul class="divide-y">
                    <li v-for="one in actions" :key="one.owner_employee_id" class="flex flex-col py-2">
                        <span class="font-medium break-words">{{ one.name }}</span>
                        <span class="text-sm text-muted-foreground">
                            {{ one.open }} berjalan ({{ one.overdue }} terlambat<template
                                v-if="one.oldest_open_days !== null"
                                >, tertua {{ one.oldest_open_days }} hari</template
                            >) · {{ one.done }} selesai ({{ one.done_late }} terlambat)
                        </span>
                    </li>
                </ul>
            </ReportSection>
        </div>
    </div>
</template>
