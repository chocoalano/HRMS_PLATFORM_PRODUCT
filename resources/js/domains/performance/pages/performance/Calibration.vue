<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { ScaleIcon } from '@lucide/vue';
import { computed } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { performanceRoutes } from '../../api/performance';
import CalibrationPanel from '../../components/CalibrationPanel.vue';
import DistributionList from '../../components/DistributionList.vue';
import NineBoxGrid from '../../components/NineBoxGrid.vue';
import { boxName, score } from '../../schemas/performance';
import type { Cycle, CycleOption, Distribution, ScoreRow, Sheet } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    cycles: CycleOption[];
    cycle: Cycle | null;
    departments: string[] | null;
    rows: ScoreRow[];
    distribution: Distribution[];
    person: Sheet | null;
}>();

const choices = computed(() => props.cycles.map((one) => ({ value: String(one.id), label: one.name })));
const choose = (cycle: string) => router.get(performanceRoutes.calibrationCycle(Number(cycle)));

const guide = {
    id: 'performance-calibration',
    tour: [
        { target: 'daftar', title: 'Daftar orang', text: 'Tekan nama untuk memeriksa dan mengubah skornya.' },
        { target: 'sebaran', title: 'Sebaran', text: 'Bandingkan rata-rata antar departemen.' },
        { target: 'kotak', title: '9-box', text: 'Letak tiap orang menurut kinerja dan potensinya.' },
    ],
    steps: [
        'Pilih nama, lihat skor mentah dan asal angkanya.',
        'Isi skor terkalibrasi atau potensi bila perlu, selalu dengan alasan.',
        'Skor mentah tidak pernah berubah, dan setiap perubahan tercatat.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Kalibrasi"
        description="Selaraskan skor antar departemen sebelum hasil diterbitkan."
    />

    <Empty v-if="!cycle" data-tour="daftar">
        <EmptyHeader>
            <EmptyMedia variant="icon"><ScaleIcon /></EmptyMedia>
            <EmptyTitle>Tidak ada yang menunggu kalibrasi Anda</EmptyTitle>
            <EmptyDescription>
                Halaman ini terisi bila HR memasukkan Anda ke komite dan penilaian siklusnya sudah ditutup.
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
            <Badge variant="outline">{{ departments ? departments.join(', ') : 'Semua departemen' }}</Badge>
        </div>

        <CalibrationPanel
            v-if="person"
            :key="`${cycle.id}-${person.employee.employee_id}`"
            :tenant="tenant"
            :cycle="cycle.id"
            :person="person"
        />

        <Card data-tour="daftar">
            <CardHeader><h2 class="text-base font-medium">Orang ({{ rows.length }})</h2></CardHeader>
            <CardContent>
                <p v-if="!rows.length" class="text-sm text-muted-foreground" role="status">
                    Tidak ada peserta di departemen Anda.
                </p>
                <ul v-else class="divide-y">
                    <li v-for="one in rows" :key="one.employee_id" class="py-3 first:pt-0 last:pb-0">
                        <Link
                            :href="performanceRoutes.calibrationPerson(cycle.id, one.employee_id)"
                            :aria-current="person?.employee.employee_id === one.employee_id ? 'true' : undefined"
                            class="flex flex-wrap items-center justify-between gap-2 rounded-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50 aria-[current]:font-semibold"
                        >
                            <span class="min-w-0 break-words">
                                {{ one.name }}
                                <span class="block text-sm font-normal text-muted-foreground">
                                    {{ one.department ?? 'Tanpa departemen' }}
                                </span>
                            </span>
                            <span class="text-sm font-normal text-muted-foreground">
                                Mentah {{ score(one.raw_score) }} · akhir {{ score(one.final_score) }} ·
                                {{ boxName(one.box_number) }}
                            </span>
                        </Link>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card data-tour="sebaran">
            <CardHeader><h2 class="text-base font-medium">Sebaran per departemen</h2></CardHeader>
            <CardContent><DistributionList :rows="distribution" /></CardContent>
        </Card>

        <Card data-tour="kotak">
            <CardHeader><h2 class="text-base font-medium">9-box</h2></CardHeader>
            <CardContent><NineBoxGrid :rows="rows" /></CardContent>
        </Card>
    </div>
</template>
