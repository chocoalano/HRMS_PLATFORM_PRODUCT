<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { TargetIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { formatDate } from '@/shared/lib/format';
import { performanceRoutes } from '../../api/performance';
import GoalList from '../../components/GoalList.vue';
import PlanPanel from '../../components/PlanPanel.vue';
import { cycleStatusLabels } from '../../schemas/performance';
import type { Cycle, CycleOption, Goal, ParentOption, Plan } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    has_record: boolean;
    cycles: CycleOption[];
    cycle: Cycle | null;
    plan: Plan | null;
    parents: ParentOption[];
    shared: Goal[];
}>();

const choices = computed(() => props.cycles.map((one) => ({ value: String(one.id), label: one.name })));
const choose = (cycle: string) => router.get(performanceRoutes.myCycle(Number(cycle)));

const guide = {
    id: 'performance-my-goals',
    tour: [
        { target: 'siklus', title: 'Siklus', text: 'Target disimpan per siklus kinerja.' },
        { target: 'ringkasan', title: 'Status', text: 'Jumlah bobot, status persetujuan, dan capaian Anda.' },
        { target: 'tambah', title: 'Tambah target', text: 'Tulis KPI atau OKR beserta bobotnya.' },
        { target: 'kirim', title: 'Kirim', text: 'Aktif saat jumlah bobot tepat 100.' },
        { target: 'bersama', title: 'Target bersama', text: 'Target perusahaan dan departemen yang bisa Anda dukung.' },
    ],
    steps: [
        'Tambahkan target hingga jumlah bobotnya 100, lalu kirim ke atasan.',
        'Target yang dikembalikan bisa diperbaiki lalu dikirim lagi.',
        'Selama siklus berjalan, isi check-in dengan angka terbaru, catatan, dan bukti.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Target saya" description="Susun target, minta persetujuan, dan catat kemajuan." />

    <div class="flex min-w-0 flex-col gap-6">
        <Notice v-if="!has_record" tone="warning"> Akun Anda belum terhubung ke data karyawan. Hubungi HR. </Notice>

        <Empty v-if="!cycle" data-tour="siklus">
            <EmptyHeader>
                <EmptyMedia variant="icon"><TargetIcon /></EmptyMedia>
                <EmptyTitle>Belum ada siklus untuk Anda</EmptyTitle>
                <EmptyDescription>Anda diberi tahu saat HR membuka penyusunan target.</EmptyDescription>
            </EmptyHeader>
        </Empty>

        <template v-else>
            <div data-tour="siklus" class="flex flex-wrap items-center gap-3">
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
                <span class="text-sm text-muted-foreground">
                    {{ formatDate(cycle.starts_on) }} - {{ formatDate(cycle.ends_on) }}
                </span>
            </div>

            <PlanPanel
                v-if="plan"
                :key="cycle.id"
                :tenant="tenant"
                :cycle="cycle.id"
                :plan="plan"
                :parents="parents"
                mine
            />

            <section v-if="shared.length" data-tour="bersama" class="flex min-w-0 flex-col gap-3">
                <h2 class="text-base font-medium">Target perusahaan dan departemen</h2>
                <GoalList :goals="shared" />
            </section>
        </template>
    </div>
</template>
