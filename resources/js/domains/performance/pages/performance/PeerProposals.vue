<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { UsersRoundIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import PeoplePicker from '@/shared/components/layout/PeoplePicker.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { performanceRoutes } from '../../api/performance';
import { usePeers } from '../../composables/useReviews';
import { cycleStatusLabels, proposalStatusLabels } from '../../schemas/performance';
import type { Cycle, CycleOption, PersonOption, Proposal, TeamProposals } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    has_record: boolean;
    cycles: CycleOption[];
    cycle: Cycle | null;
    open: boolean;
    takes_part: boolean;
    max_peers: number;
    proposals: Proposal[];
    candidates: PersonOption[];
    team: TeamProposals[];
}>();

const peers = usePeers(props.tenant);
const { form, busy, error } = peers;
const choices = computed(() => props.cycles.map((one) => ({ value: String(one.id), label: one.name })));
const choose = (cycle: string) => router.get(performanceRoutes.peersCycle(Number(cycle)));
const variant = (status: Proposal['status']) =>
    status === 'approved' ? 'default' : status === 'rejected' ? 'destructive' : 'secondary';

const guide = {
    id: 'performance-peer-proposals',
    tour: [
        { target: 'siklus', title: 'Siklus', text: 'Pilih siklus yang mau Anda lihat.' },
        { target: 'usulan', title: 'Usulan Anda', text: 'Rekan yang Anda usulkan beserta jawaban atasan.' },
        { target: 'pilih', title: 'Usulkan rekan', text: 'Pilih orang yang cukup mengenal pekerjaan Anda.' },
        { target: 'tanggapi', title: 'Usulan tim', text: 'Setujui atau tolak usulan bawahan Anda.' },
    ],
    steps: [
        'Pilih rekan yang akan menilai Anda, lalu kirim usulannya.',
        'Atasan menyetujui atau menolak tiap usulan.',
        'Sesudah penilaian dibuka, daftar ini tidak bisa diubah lagi.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Rekan penilai"
        description="Usulkan rekan yang menilai Anda, dan tanggapi usulan tim."
    />

    <div class="flex min-w-0 flex-col gap-6">
        <Notice v-if="!has_record" tone="warning"> Akun Anda belum terhubung ke data karyawan. Hubungi HR. </Notice>
        <Notice v-if="error" tone="danger">{{ error }}</Notice>

        <Empty v-if="!cycle" data-tour="siklus">
            <EmptyHeader>
                <EmptyMedia variant="icon"><UsersRoundIcon /></EmptyMedia>
                <EmptyTitle>Belum ada siklus dengan penilaian rekan</EmptyTitle>
                <EmptyDescription>Muncul setelah HR membuka siklus yang memakai penilaian rekan.</EmptyDescription>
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
            </div>
            <Notice v-if="!open">Daftar rekan penilai sudah ditutup untuk siklus ini.</Notice>

            <Card v-if="takes_part" data-tour="usulan">
                <CardHeader><h2 class="text-base font-medium">Usulan Anda</h2></CardHeader>
                <CardContent>
                    <p v-if="!proposals.length" class="text-sm text-muted-foreground" role="status">
                        Belum ada rekan yang Anda usulkan.
                    </p>
                    <ul v-else class="divide-y">
                        <li
                            v-for="one in proposals"
                            :key="one.id"
                            class="flex flex-wrap items-center justify-between gap-2 py-2"
                        >
                            <span class="min-w-0 break-words">{{ one.name }}</span>
                            <span class="flex items-center gap-2">
                                <Badge :variant="variant(one.status)">{{ proposalStatusLabels[one.status] }}</Badge>
                                <Button
                                    v-if="open"
                                    variant="ghost"
                                    size="sm"
                                    :disabled="busy"
                                    :aria-label="`Tarik usulan ${one.name}`"
                                    @click="peers.withdraw(one.id)"
                                >
                                    Tarik
                                </Button>
                            </span>
                        </li>
                    </ul>
                </CardContent>
            </Card>

            <Card v-if="takes_part && open" data-tour="pilih">
                <CardHeader class="flex flex-col gap-1">
                    <h2 class="text-base font-medium">Usulkan rekan</h2>
                    <p class="text-sm text-muted-foreground">
                        Paling banyak {{ max_peers }}. Atasan, bawahan, dan diri sendiri tidak termasuk.
                    </p>
                </CardHeader>
                <CardContent class="flex flex-col items-start gap-3">
                    <p v-if="!candidates.length" class="text-sm text-muted-foreground" role="status">
                        Tidak ada lagi yang bisa diusulkan.
                    </p>
                    <template v-else>
                        <PeoplePicker id="peers" v-model="form.peer_ids" class="w-full" :people="candidates" />
                        <Button
                            :disabled="form.processing || !form.peer_ids.length"
                            :aria-busy="form.processing"
                            @click="peers.propose(cycle.id)"
                        >
                            <Spinner v-if="form.processing" />
                            Kirim usulan
                        </Button>
                    </template>
                </CardContent>
            </Card>

            <section v-if="team.length" data-tour="tanggapi" class="flex min-w-0 flex-col gap-3">
                <h2 class="text-base font-medium">Usulan yang bisa Anda tanggapi</h2>
                <Card v-for="person in team" :key="person.employee_id">
                    <CardHeader class="flex flex-col gap-1">
                        <h3 class="font-medium break-words">{{ person.name }}</h3>
                        <p class="text-sm break-words text-muted-foreground">
                            {{ person.manager ? `Atasan ${person.manager}` : 'Belum punya atasan' }}
                        </p>
                    </CardHeader>
                    <CardContent>
                        <ul class="divide-y">
                            <li
                                v-for="one in person.proposals"
                                :key="one.id"
                                class="flex flex-wrap items-center justify-between gap-2 py-2"
                            >
                                <span class="min-w-0 break-words">{{ one.name }}</span>
                                <span class="flex flex-wrap items-center gap-2">
                                    <Badge :variant="variant(one.status)">{{ proposalStatusLabels[one.status] }}</Badge>
                                    <template v-if="open">
                                        <Button
                                            v-if="one.status !== 'approved'"
                                            size="sm"
                                            :disabled="busy"
                                            :aria-label="`Setujui ${one.name} untuk ${person.name}`"
                                            @click="peers.decide(one.id, true)"
                                        >
                                            Setujui
                                        </Button>
                                        <Button
                                            v-if="one.status !== 'rejected'"
                                            variant="outline"
                                            size="sm"
                                            :disabled="busy"
                                            :aria-label="`Tolak ${one.name} untuk ${person.name}`"
                                            @click="peers.decide(one.id, false)"
                                        >
                                            Tolak
                                        </Button>
                                    </template>
                                </span>
                            </li>
                        </ul>
                    </CardContent>
                </Card>
            </section>
        </template>
    </div>
</template>
