<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { Grid3x3Icon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { performanceRoutes } from '../../api/performance';
import NineBoxGrid from '../../components/NineBoxGrid.vue';
import { cycleStatusLabels } from '../../schemas/performance';
import type { Cycle, CycleOption, ScoreRow } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    company: boolean;
    cycles: CycleOption[];
    cycle: Cycle | null;
    rows: ScoreRow[];
}>();

const choices = computed(() => props.cycles.map((one) => ({ value: String(one.id), label: one.name })));
const choose = (cycle: string) => router.get(performanceRoutes.nineBoxCycle(Number(cycle)));

const guide = {
    id: 'performance-nine-box',
    tour: [{ target: 'kotak', title: '9-box', text: 'Letak tiap orang menurut kinerja dan potensinya.' }],
    steps: [
        'Pilih siklusnya.',
        'Kanan berarti kinerja lebih tinggi, atas berarti potensi lebih tinggi.',
        'Yang belum punya skor atau potensi didaftar di bawah.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="9-box"
        :description="company ? 'Peta talenta seluruh perusahaan.' : 'Peta talenta tim Anda.'"
    />

    <Empty v-if="!cycle" data-tour="kotak">
        <EmptyHeader>
            <EmptyMedia variant="icon"><Grid3x3Icon /></EmptyMedia>
            <EmptyTitle>Belum ada siklus yang bisa dipetakan</EmptyTitle>
            <EmptyDescription>
                {{
                    company
                        ? 'Peta muncul sesudah penilaian sebuah siklus ditutup.'
                        : 'Peta tim Anda muncul sesudah hasil siklus diterbitkan.'
                }}
            </EmptyDescription>
        </EmptyHeader>
    </Empty>

    <div v-else class="flex min-w-0 flex-col gap-6">
        <div class="flex flex-wrap items-center gap-3">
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
        <Notice v-if="cycle.status === 'calibration'">
            Belum terbit: komite masih bisa mengubahnya. Posisi Anda sendiri tidak ditampilkan.
        </Notice>
        <Card data-tour="kotak">
            <CardContent><NineBoxGrid :rows="rows" /></CardContent>
        </Card>
    </div>
</template>
