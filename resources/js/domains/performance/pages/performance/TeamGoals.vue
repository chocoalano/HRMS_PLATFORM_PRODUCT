<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { UsersIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { performanceRoutes } from '../../api/performance';
import PlanPanel from '../../components/PlanPanel.vue';
import PotentialCard from '../../components/PotentialCard.vue';
import { cycleStatusLabels, percent, planStatusLabels, planVariant } from '../../schemas/performance';
import type { Cycle, CycleOption, Member, ParentOption, Plan, PotentialRow } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    has_record: boolean;
    cycles: CycleOption[];
    cycle: Cycle | null;
    team: Member[];
    plan: Plan | null;
    parents: ParentOption[];
    potentials: PotentialRow[];
}>();

const choices = computed(() => props.cycles.map((one) => ({ value: String(one.id), label: one.name })));
const choose = (cycle: string) => router.get(performanceRoutes.teamCycle(Number(cycle)));
const waiting = computed(() => props.team.filter((one) => one.plan_status === 'submitted').length);

const guide = {
    id: 'performance-team-goals',
    tour: [
        { target: 'siklus', title: 'Siklus', text: 'Pilih siklus yang mau Anda lihat.' },
        { target: 'tim', title: 'Anggota tim', text: 'Bawahan langsung Anda beserta status targetnya.' },
        { target: 'rencana', title: 'Target anggota', text: 'Periksa lalu setujui atau kembalikan dengan catatan.' },
        { target: 'potensi', title: 'Potensi', text: 'Selama penilaian dibuka, nilai potensi tiap bawahan.' },
    ],
    steps: [
        'Pilih nama untuk membuka targetnya.',
        'Setujui bila sudah sesuai, atau kembalikan dengan catatan perbaikan.',
        'Target yang diubah sesudah disetujui kembali menunggu pengiriman.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Target tim" description="Setujui target bawahan dan pantau kemajuannya." />

    <div class="flex min-w-0 flex-col gap-6">
        <Notice v-if="!has_record" tone="warning"> Akun Anda belum terhubung ke data karyawan. Hubungi HR. </Notice>

        <Empty v-if="!cycle" data-tour="siklus">
            <EmptyHeader>
                <EmptyMedia variant="icon"><UsersIcon /></EmptyMedia>
                <EmptyTitle>Belum ada anggota tim di siklus mana pun</EmptyTitle>
                <EmptyDescription>
                    Anggota muncul setelah HR membuka siklus dan struktur pelaporan menunjuk Anda sebagai atasan.
                </EmptyDescription>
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
                <span v-if="waiting" class="text-sm text-muted-foreground">{{ waiting }} menunggu Anda</span>
            </div>

            <Card data-tour="tim">
                <CardContent>
                    <p v-if="!team.length" class="text-sm text-muted-foreground" role="status">
                        Tidak ada bawahan langsung Anda di siklus ini.
                    </p>
                    <ul v-else class="divide-y">
                        <li v-for="one in team" :key="one.employee_id" class="py-3 first:pt-0 last:pb-0">
                            <Link
                                :href="performanceRoutes.teamPlan(cycle.id, one.employee_id)"
                                preserve-scroll
                                :aria-current="plan?.employee_id === one.employee_id ? 'true' : undefined"
                                class="flex flex-wrap items-center justify-between gap-2 rounded-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50 aria-[current]:font-semibold"
                            >
                                <span class="min-w-0 break-words">
                                    {{ one.name }}
                                    <span class="block text-sm font-normal text-muted-foreground">
                                        {{ one.number }}{{ one.position ? ` · ${one.position}` : '' }}
                                    </span>
                                </span>
                                <span class="flex flex-wrap items-center gap-2 text-sm font-normal">
                                    <Badge :variant="planVariant(one.plan_status)">
                                        {{ planStatusLabels[one.plan_status] }}
                                    </Badge>
                                    <span class="text-muted-foreground">{{ percent(one.progress) }}</span>
                                </span>
                            </Link>
                        </li>
                    </ul>
                </CardContent>
            </Card>

            <div v-if="potentials.length" data-tour="potensi">
                <PotentialCard :key="cycle.id" :tenant="tenant" :cycle="cycle.id" :rows="potentials" />
            </div>

            <section v-if="plan" data-tour="rencana" class="flex min-w-0 flex-col gap-3">
                <h2 class="text-base font-medium break-words">Target {{ plan.name }}</h2>
                <PlanPanel
                    :key="`${cycle.id}-${plan.employee_id}`"
                    :tenant="tenant"
                    :cycle="cycle.id"
                    :plan="plan"
                    :parents="parents"
                    :mine="false"
                />
            </section>
        </template>
    </div>
</template>
