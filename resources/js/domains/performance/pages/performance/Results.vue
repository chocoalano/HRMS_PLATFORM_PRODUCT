<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { formatDate } from '@/shared/lib/format';
import { performanceRoutes } from '../../api/performance';
import ChangeList from '../../components/ChangeList.vue';
import OutcomeDetail from '../../components/OutcomeDetail.vue';
import { boxName, groupLabels, score } from '../../schemas/performance';
import type { Completion, Cycle, ScoreRow, Sheet } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    cycle: Cycle;
    ready: boolean;
    completion: Completion[];
    results: ScoreRow[];
    sheet: Sheet | null;
}>();

const sent = (value: boolean | null) => (value === null ? 'tidak diminta' : value ? 'sudah' : 'belum');
const threshold = computed(() => props.cycle.settings.anonymity_threshold);

const guide = {
    id: 'performance-results',
    tour: [
        { target: 'kelengkapan', title: 'Kelengkapan', text: 'Berapa penilaian yang sudah masuk untuk tiap orang.' },
        { target: 'skor', title: 'Skor', text: 'Tekan nama untuk rincian per kompetensi dan komentar.' },
    ],
    steps: [
        'Selama penilaian berjalan, hanya jumlah yang sudah mengirim yang terlihat.',
        'Sesudah penilaian ditutup, skor dan komentar tampil.',
        'Kelompok rekan atau bawahan yang terlalu sedikit digabung atau tidak ditampilkan.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="ready ? 'Hasil penilaian' : 'Kelengkapan penilaian'"
        :description="cycle.name"
        :back="{ href: performanceRoutes.cycle(cycle.id), label: cycle.name }"
    />

    <div class="flex min-w-0 flex-col gap-6">
        <Notice v-if="!ready">
            Skor dan komentar baru tampil setelah penilaian ditutup, agar jawaban seseorang tidak bisa ditebak.
        </Notice>
        <Notice v-else>
            Kelompok rekan atau bawahan baru tampil bila sekurangnya {{ threshold }} orang menjawab. Skor Anda sendiri
            tidak ada di daftar ini.
        </Notice>

        <Card v-if="sheet" data-tour="rincian">
            <CardHeader class="flex flex-col gap-1">
                <h2 class="text-base font-medium break-words">{{ sheet.employee.name }}</h2>
                <p class="text-sm text-muted-foreground">
                    Akhir {{ score(sheet.employee.final_score) }} · mentah {{ score(sheet.employee.raw_score) }} ·
                    target {{ score(sheet.employee.kpi) }} · kompetensi {{ score(sheet.employee.competency) }} · kotak
                    {{ boxName(sheet.employee.box_number) }}
                </p>
                <p class="text-sm text-muted-foreground">
                    <template v-if="sheet.employee.groups.length">
                        {{
                            sheet.employee.groups
                                .map((one) => `${groupLabels[one.group]}: ${one.responses} jawaban`)
                                .join(' · ')
                        }}
                    </template>
                    <template v-else>Belum ada jawaban yang bisa ditampilkan.</template>
                </p>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <OutcomeDetail :competencies="sheet.competencies" :summaries="sheet.summaries" />
                <div class="flex flex-col gap-1">
                    <h3 class="font-medium">Riwayat kalibrasi</h3>
                    <ChangeList :changes="sheet.history" />
                </div>
                <div v-if="sheet.employee.acknowledged_on" class="flex flex-col gap-1 text-sm">
                    <h3 class="text-base font-medium">Pengakuan</h3>
                    <p>Diakui {{ formatDate(sheet.employee.acknowledged_on) }}.</p>
                    <p v-if="sheet.response" class="break-words text-muted-foreground">{{ sheet.response }}</p>
                </div>
            </CardContent>
        </Card>

        <Card v-if="ready" data-tour="skor">
            <CardContent>
                <p v-if="!results.length" class="text-sm text-muted-foreground" role="status">Tidak ada peserta.</p>
                <ul v-else class="divide-y">
                    <li v-for="one in results" :key="one.employee_id" class="py-3 first:pt-0 last:pb-0">
                        <Link
                            :href="performanceRoutes.result(cycle.id, one.employee_id)"
                            :aria-current="sheet?.employee.employee_id === one.employee_id ? 'true' : undefined"
                            class="flex flex-wrap items-center justify-between gap-2 rounded-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50 aria-[current]:font-semibold"
                        >
                            <span class="min-w-0 break-words">
                                {{ one.name }}
                                <span class="block text-sm font-normal text-muted-foreground">{{ one.number }}</span>
                            </span>
                            <span class="text-sm font-normal text-muted-foreground">
                                Akhir {{ score(one.final_score) }} · target {{ score(one.kpi) }} · kompetensi
                                {{ score(one.competency) }} · {{ boxName(one.box_number) }}
                                <template v-if="one.calibrated_score"> · dikalibrasi</template>
                                <template v-if="one.acknowledged_on"> · diakui</template>
                            </span>
                        </Link>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card data-tour="kelengkapan">
            <CardHeader><h2 class="text-base font-medium">Kelengkapan</h2></CardHeader>
            <CardContent>
                <p v-if="!completion.length" class="text-sm text-muted-foreground" role="status">
                    Belum ada penilaian. Penilaian dibuat saat tahapnya dibuka.
                </p>
                <ul v-else class="divide-y">
                    <li v-for="one in completion" :key="one.employee_id" class="flex flex-col gap-1 py-2">
                        <span class="font-medium break-words">{{ one.name }}</span>
                        <span class="text-sm text-muted-foreground">
                            Diri sendiri {{ sent(one.own) }} · atasan {{ sent(one.manager) }} · rekan
                            {{ one.peers_sent }}/{{ one.peers }} · bawahan {{ one.subordinates_sent }}/{{
                                one.subordinates
                            }}
                        </span>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
