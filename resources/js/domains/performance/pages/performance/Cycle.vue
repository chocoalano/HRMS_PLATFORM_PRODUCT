<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { PencilIcon, PlusIcon, Trash2Icon, UserMinusIcon, UsersIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import PeoplePicker from '@/shared/components/layout/PeoplePicker.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { performanceRoutes } from '../../api/performance';
import CheckinDialog from '../../components/CheckinDialog.vue';
import CommitteeCard from '../../components/CommitteeCard.vue';
import CycleCompetenciesCard from '../../components/CycleCompetenciesCard.vue';
import CycleDialog from '../../components/CycleDialog.vue';
import GoalDialog from '../../components/GoalDialog.vue';
import GoalList from '../../components/GoalList.vue';
import { useCycleActions, useCycleForm } from '../../composables/useCycles';
import { useCheckin, useGoalEditor } from '../../composables/useGoals';
import {
    cadenceLabels,
    cycleStatusLabels,
    nextStep,
    unscored,
    percent,
    planStatusLabels,
    planVariant,
    scopeLabels,
} from '../../schemas/performance';
import type {
    CommitteeMember,
    Cycle,
    CycleCompetency,
    Goal,
    GoalLevel,
    Member,
    ParentOption,
    PersonOption,
} from '../../types/performance';

const props = defineProps<{
    tenant: string;
    cycle: Cycle;
    members: Member[];
    goals: Goal[];
    parents: ParentOption[];
    eligible: PersonOption[];
    competencies: CycleCompetency[];
    library: { id: number; name: string }[];
    departments: string[];
    branches: string[];
    positions: string[];
    committee: CommitteeMember[];
    candidates: PersonOption[];
}>();

const editor = useCycleForm(props.tenant, () => props.cycle.settings);
const actions = useCycleActions(props.tenant, () => props.cycle.id);
const goalEditor = useGoalEditor(props.tenant);
const checkin = useCheckin(props.tenant);
const { people, peopleError, advancing, adding, removing, discarding, busy, refusal } = actions;
const { removing: removingGoal } = goalEditor;

const search = ref('');
const shown = computed(() => {
    const word = search.value.trim().toLowerCase();

    return props.members.filter((one) =>
        `${one.name} ${one.number} ${one.department ?? ''}`.toLowerCase().includes(word),
    );
});

const step = computed(() => nextStep(props.cycle.status));
/** What the step costs, said before it is taken: it cannot be taken back. */
const cost = computed(() =>
    [
        step.value?.consequence,
        step.value?.status === 'review' ? unscored(props.members, props.cycle.settings) : null,
        'Tahap tidak bisa dimundurkan.',
    ]
        .filter(Boolean)
        .join(' '),
);
/** People and competencies change until reviews start. */
const open = computed(() => ['draft', 'goal_setting', 'in_progress'].includes(props.cycle.status));
const takesShared = computed(() => open.value);
const running = computed(() => props.cycle.status === 'in_progress');
const reviewed = computed(() => !open.value);

const asking = computed({ get: () => removing.value !== null, set: (now) => !now && (removing.value = null) });
const askingGoal = computed({
    get: () => removingGoal.value !== null,
    set: (now) => !now && (removingGoal.value = null),
});

const where = (level: GoalLevel) => ({ cycle: props.cycle.id, level, employee: null });

const guide = {
    id: 'performance-cycle',
    tour: [
        { target: 'tahap', title: 'Tahap siklus', text: 'Siklus maju satu langkah setiap kali Anda menekannya.' },
        { target: 'peserta', title: 'Peserta', text: 'Tambah atau keluarkan peserta dan lihat target mereka.' },
        {
            target: 'target-bersama',
            title: 'Target bersama',
            text: 'Target perusahaan dan departemen yang bisa didukung target pribadi.',
        },
        { target: 'kompetensi', title: 'Kompetensi', text: 'Pilih kompetensi yang dinilai pada siklus ini.' },
        { target: 'komite', title: 'Komite kalibrasi', text: 'Siapa yang boleh menyelaraskan skor, dan untuk mana.' },
    ],
    steps: [
        'Selagi draf, atur pengaturan, kompetensi, dan target bersama.',
        'Buka penyusunan target: peserta diambil sesuai cakupan dan diberi tahu.',
        'Atasan menyetujui target tiap peserta. Lalu mulai masa berjalan agar check-in bisa diisi.',
        'Buka penilaian di akhir periode, lalu tutup sesudah semua mengirim untuk melihat skor.',
        'Sebelum membuka penilaian, baca kotak konfirmasinya: peserta yang disebut di sana tidak akan mendapat nilai akhir.',
        'Sesudah komite selesai mengalibrasi, terbitkan hasilnya.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="cycle.name"
        :description="`${formatDate(cycle.starts_on)} - ${formatDate(cycle.ends_on)}`"
        :back="{ href: performanceRoutes.cycles, label: 'Siklus kinerja' }"
    >
        <template #actions>
            <Button
                v-if="cycle.status !== 'published' && cycle.status !== 'closed'"
                variant="outline"
                @click="editor.open(cycle)"
            >
                <PencilIcon aria-hidden="true" />
                Ubah
            </Button>
            <Button v-if="cycle.status === 'draft'" variant="ghost" @click="discarding = true">
                <Trash2Icon aria-hidden="true" />
                Hapus draf
            </Button>
        </template>
    </PageHeader>

    <Notice v-if="refusal" tone="danger" class="mb-6">{{ refusal }}</Notice>

    <div class="flex min-w-0 flex-col gap-6">
        <Card data-tour="tahap">
            <CardContent class="flex flex-wrap items-center justify-between gap-3">
                <div class="flex min-w-0 flex-col gap-1 text-sm">
                    <span><Badge variant="outline">{{ cycleStatusLabels[cycle.status] }}</Badge></span>
                    <span class="break-words text-muted-foreground">
                        {{ scopeLabels[cycle.scope_kind] }}
                        <template v-if="cycle.scope_names.length">: {{ cycle.scope_names.join(', ') }}</template>
                        · masuk paling lambat {{ formatDate(cycle.join_until) }} · check-in
                        {{ cadenceLabels[cycle.cadence].toLowerCase() }}
                    </span>
                    <span class="text-muted-foreground">
                        KPI/OKR {{ cycle.settings.kpi_weight }}% · kompetensi {{ cycle.settings.competency_weight }}%
                    </span>
                </div>
                <span class="flex flex-wrap items-center gap-2">
                    <Button v-if="reviewed" as-child variant="outline">
                        <Link :href="performanceRoutes.results(cycle.id)">
                            {{ cycle.status === 'review' ? 'Kelengkapan penilaian' : 'Hasil penilaian' }}
                        </Link>
                    </Button>
                    <Button v-if="step" :disabled="busy" @click="advancing = true">{{ step.label }}</Button>
                </span>
            </CardContent>
        </Card>

        <Card data-tour="peserta">
            <CardHeader class="flex flex-row flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Peserta ({{ members.length }})</h2>
                <span v-if="open" class="flex flex-wrap items-center gap-2">
                    <Button variant="outline" size="sm" :disabled="busy" @click="actions.addFromScope">
                        <UsersIcon aria-hidden="true" />
                        Ambil sesuai cakupan
                    </Button>
                    <Button variant="outline" size="sm" @click="actions.openPeople">
                        <PlusIcon aria-hidden="true" />
                        Pilih karyawan
                    </Button>
                </span>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <p v-if="!members.length" class="text-sm text-muted-foreground" role="status">
                    Belum ada peserta. Saat siklus dibuka, peserta diambil sesuai cakupan.
                </p>
                <template v-else>
                    <Input
                        v-model="search"
                        type="search"
                        placeholder="Cari nama, nomor, atau departemen"
                        aria-label="Cari peserta"
                    />
                    <p v-if="!shown.length" class="text-sm text-muted-foreground" role="status">
                        Tidak ada yang cocok.
                    </p>
                    <ul v-else class="divide-y">
                        <li
                            v-for="one in shown"
                            :key="one.employee_id"
                            class="flex flex-wrap items-center justify-between gap-2 py-3"
                        >
                            <div class="flex min-w-0 flex-col gap-1">
                                <Link
                                    v-if="cycle.status !== 'draft'"
                                    :href="performanceRoutes.teamPlan(cycle.id, one.employee_id)"
                                    class="font-medium break-words underline-offset-4 hover:underline"
                                >
                                    {{ one.name }}
                                </Link>
                                <span v-else class="font-medium break-words">{{ one.name }}</span>
                                <span class="text-sm break-words text-muted-foreground">
                                    {{ one.number }} · {{ one.department ?? 'Tanpa departemen' }} ·
                                    {{ one.manager ? `atasan ${one.manager}` : 'belum punya atasan' }}
                                </span>
                            </div>
                            <span class="flex flex-wrap items-center gap-2 text-sm">
                                <Badge v-if="one.has_left" variant="destructive">Sudah keluar</Badge>
                                <Badge :variant="planVariant(one.plan_status)">{{
                                    planStatusLabels[one.plan_status]
                                }}</Badge>
                                <span class="text-muted-foreground">
                                    {{ one.goals }} target · {{ percent(one.progress) }}
                                </span>
                                <Button
                                    v-if="open && !one.goals"
                                    variant="ghost"
                                    size="icon-sm"
                                    :aria-label="`Keluarkan ${one.name}`"
                                    @click="removing = { id: one.employee_id, name: one.name }"
                                >
                                    <UserMinusIcon aria-hidden="true" />
                                </Button>
                            </span>
                        </li>
                    </ul>
                </template>
            </CardContent>
        </Card>

        <section data-tour="target-bersama" class="flex min-w-0 flex-col gap-3">
            <div class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Target perusahaan dan departemen</h2>
                <span v-if="takesShared" class="flex flex-wrap items-center gap-2">
                    <Button variant="outline" size="sm" @click="goalEditor.open(where('company'))">
                        <PlusIcon aria-hidden="true" />
                        Target perusahaan
                    </Button>
                    <Button variant="outline" size="sm" @click="goalEditor.open(where('department'))">
                        <PlusIcon aria-hidden="true" />
                        Target departemen
                    </Button>
                </span>
            </div>
            <p v-if="!goals.length" class="text-sm text-muted-foreground" role="status">Belum ada target bersama.</p>
            <GoalList
                v-else
                :goals="goals"
                :can-edit="takesShared"
                :can-check-in="running"
                @edit="(goal) => goalEditor.open(where(goal.level), goal)"
                @remove="(goal) => (removingGoal = goal)"
                @check-in="checkin.ask"
            />
        </section>

        <div data-tour="kompetensi">
            <CycleCompetenciesCard
                :tenant="tenant"
                :cycle="cycle.id"
                :held="competencies"
                :library="library"
                :departments="departments"
                :positions="positions"
                :editable="open"
            />
        </div>
        <div data-tour="komite">
            <CommitteeCard
                :tenant="tenant"
                :cycle="cycle.id"
                :members="committee"
                :candidates="candidates"
                :departments="departments"
                :editable="cycle.status !== 'published' && cycle.status !== 'closed'"
            />
        </div>
    </div>

    <CycleDialog :editor="editor" :departments="departments" :branches="branches" />
    <GoalDialog :editor="goalEditor" :parents="parents" :departments="departments" />
    <CheckinDialog :checkin="checkin" />

    <Dialog v-model:open="adding">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Tambah peserta</DialogTitle>
                <DialogDescription
                    >Hanya yang masih bekerja dan masuk paling lambat pada batas tanggal.</DialogDescription
                >
            </DialogHeader>
            <PeoplePicker id="cycle-people" v-model="people.employee_ids" :people="eligible" />
            <p v-if="peopleError" class="text-sm text-destructive" role="alert">{{ peopleError }}</p>
            <DialogFooter>
                <Button variant="ghost" @click="adding = false">Batal</Button>
                <Button
                    :disabled="people.processing || !people.employee_ids.length"
                    :aria-busy="people.processing"
                    @click="actions.addChosen"
                >
                    <Spinner v-if="people.processing" />
                    Tambahkan
                </Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>

    <ConfirmDialog
        v-if="step"
        v-model:open="advancing"
        :title="`${step.label}?`"
        :description="cost"
        :confirm-label="step.label"
        :processing="busy"
        @confirm="actions.advance(step.status)"
    />
    <ConfirmDialog
        v-model:open="asking"
        title="Keluarkan peserta?"
        :description="`${removing?.name} tidak lagi ikut siklus ini.`"
        confirm-label="Keluarkan"
        destructive
        :processing="busy"
        @confirm="actions.removePerson"
    />
    <ConfirmDialog
        v-model:open="discarding"
        title="Hapus draf siklus?"
        :description="`${cycle.name} beserta peserta dan targetnya dihapus.`"
        confirm-label="Hapus draf"
        destructive
        :processing="busy"
        @confirm="actions.discard"
    />
    <ConfirmDialog
        v-model:open="askingGoal"
        title="Hapus target?"
        :description="`${removingGoal?.title} dihapus. Target di bawahnya kehilangan induknya.`"
        confirm-label="Hapus target"
        destructive
        @confirm="goalEditor.remove"
    />
</template>
