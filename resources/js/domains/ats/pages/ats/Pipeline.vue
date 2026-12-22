<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { KanbanIcon, PlusIcon, SlidersHorizontalIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import {
    Empty,
    EmptyContent,
    EmptyDescription,
    EmptyHeader,
    EmptyMedia,
    EmptyTitle,
} from '@/shared/components/ui/empty';
import { pipelineRoutes } from '../../api/pipeline';
import { requisitionRoutes } from '../../api/requisitions';
import AddCandidateDialog from '../../components/AddCandidateDialog.vue';
import ApplicationMenu from '../../components/ApplicationMenu.vue';
import ReasonDialog from '../../components/ReasonDialog.vue';
import StageDialog from '../../components/StageDialog.vue';
import { useMoves } from '../../composables/usePipeline';
import { columns, daysInStage, pipelineNotice, stillRuns } from '../../schemas/pipeline';
import type { Card, Choice, PipelineAllowed, PipelineRequisition, Stage } from '../../types/pipeline';

const props = defineProps<{
    tenant: string;
    requisition: PipelineRequisition;
    stages: Stage[];
    cards: Card[];
    choices: Choice[];
    can: PipelineAllowed;
}>();

const adding = ref(false);
const arranging = ref(false);
const { form, asking, moving, refusal, reasonError, move, withdraw, confirm, close } = useMoves(props.tenant);

const board = computed(() => columns(props.stages, props.cards));
const withdrawn = computed(() => props.cards.filter((card) => card.status === 'withdrawn'));
const picked = computed(() => props.cards.filter((card) => card.status === 'hired').length);
const running = computed(() => props.cards.filter((card) => stillRuns(card.status)).length);
const notice = computed(() => (props.stages.length ? pipelineNotice(props.requisition.status, running.value) : null));
const stageName = (card: Card) => props.stages.find((stage) => stage.id === card.stage_id)?.name ?? '';

const guide = computed(() => ({
    id: 'ats-pipeline',
    tour: [
        {
            target: 'ringkasan',
            title: 'Kuota',
            text: 'Berapa yang sudah terpilih dari jumlah yang diminta.',
        },
        {
            target: 'papan',
            title: 'Papan per tahap',
            text: 'Satu kolom per tahap. Buka nama kandidat untuk rincian, wawancara, dan penilaian.',
        },
        {
            target: 'tindakan-lowongan',
            title: 'Kandidat dan tahap',
            text: 'Masukkan kandidat ke lowongan ini, atau ganti nama dan urutan tahapnya.',
        },
    ],
    steps: [
        'Pindahkan kandidat lewat tombol tiga titik di kartunya. Tombol itu bisa dipakai dengan papan ketik.',
        'Menolak butuh alasan. Mundur dicatat bila kandidat sendiri yang berhenti; alasannya boleh kosong.',
        'Kandidat hanya bisa dimasukkan atau dimajukan selama lowongan dibuka dan persetujuan datanya berlaku.',
        'Tahap terpilih tidak bisa diisi melebihi jumlah orang yang diminta.',
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="requisition.title"
        :head-title="`Pipeline ${requisition.number}`"
        :description="`Pipeline ${requisition.number} · ${requisition.position_title}`"
        :back="{ href: requisitionRoutes.requisition(requisition.id), label: 'Permintaan tenaga kerja' }"
    >
        <template #actions>
            <div v-if="can.add || can.stages" class="flex flex-wrap gap-2" data-tour="tindakan-lowongan">
                <Button v-if="can.stages" variant="outline" @click="arranging = true">
                    <SlidersHorizontalIcon aria-hidden="true" />
                    Atur tahap
                </Button>
                <Button v-if="can.add" @click="adding = true">
                    <PlusIcon aria-hidden="true" />
                    Masukkan kandidat
                </Button>
            </div>
        </template>
    </PageHeader>

    <Notice v-if="notice" tone="warning" class="mb-4">{{ notice }}</Notice>
    <Notice v-if="refusal" tone="danger" class="mb-4">{{ refusal }}</Notice>

    <Empty v-if="!stages.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><KanbanIcon /></EmptyMedia>
            <EmptyTitle>Pipeline belum dibuka</EmptyTitle>
            <EmptyDescription>Tahap dibuat saat rekrutmen untuk permintaan ini dibuka.</EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
            <Button as-child variant="outline">
                <Link :href="requisitionRoutes.requisition(requisition.id)">Buka permintaannya</Link>
            </Button>
        </EmptyContent>
    </Empty>

    <template v-else>
        <p data-tour="ringkasan" class="mb-3 text-sm text-muted-foreground">
            {{ picked }} dari {{ requisition.headcount }} orang terpilih · {{ running }} masih berproses
            <span v-if="!cards.length"> · Belum ada kandidat di lowongan ini.</span>
        </p>

        <div data-tour="papan" class="flex flex-col gap-3 md:flex-row md:items-start md:overflow-x-auto md:pb-2">
            <section
                v-for="column in board"
                :key="column.stage.id"
                :aria-labelledby="`stage-${column.stage.id}`"
                class="flex min-w-0 flex-col gap-2 rounded-xl border bg-muted/40 p-3 md:w-64 md:shrink-0"
            >
                <h2
                    :id="`stage-${column.stage.id}`"
                    class="flex items-center justify-between gap-2 text-sm font-medium"
                >
                    <span class="min-w-0 break-words">{{ column.stage.name }}</span>
                    <Badge variant="outline">{{ column.cards.length }}</Badge>
                </h2>
                <p v-if="!column.cards.length" class="text-xs text-muted-foreground">Kosong</p>
                <ul v-else class="flex flex-col gap-2">
                    <li
                        v-for="card in column.cards"
                        :key="card.id"
                        class="flex items-start justify-between gap-2 rounded-lg border bg-card p-3 shadow-xs"
                    >
                        <div class="flex min-w-0 flex-col gap-1">
                            <span v-if="card.removed" class="text-sm text-muted-foreground">{{ card.name }}</span>
                            <Link
                                v-else
                                :href="pipelineRoutes.application(card.id)"
                                class="rounded-sm text-sm font-medium break-words underline-offset-4 outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
                            >
                                {{ card.name }}
                            </Link>
                            <span class="text-xs text-muted-foreground">{{ daysInStage(card.days) }}</span>
                            <Badge v-if="!card.consent_covers" variant="destructive" class="w-fit">
                                Persetujuan habis
                            </Badge>
                        </div>
                        <ApplicationMenu
                            v-if="!card.removed"
                            :name="card.name"
                            :stages="stages"
                            :card="card"
                            :allowed="can"
                            :href="pipelineRoutes.application(card.id)"
                            :busy="moving === card.id"
                            @move="(stage) => move(card, stage)"
                            @withdraw="withdraw(card)"
                        />
                    </li>
                </ul>
            </section>
        </div>

        <section v-if="withdrawn.length" aria-labelledby="pl-withdrawn" class="mt-6 flex flex-col gap-2">
            <h2 id="pl-withdrawn" class="text-sm font-medium">Mundur ({{ withdrawn.length }})</h2>
            <ul class="divide-y rounded-xl border">
                <li v-for="card in withdrawn" :key="card.id" class="flex items-center justify-between gap-3 px-3 py-2">
                    <span class="min-w-0 text-sm break-words">
                        <span v-if="card.removed" class="text-muted-foreground">{{ card.name }}</span>
                        <Link
                            v-else
                            :href="pipelineRoutes.application(card.id)"
                            class="font-medium underline underline-offset-4"
                        >
                            {{ card.name }}
                        </Link>
                        <span class="text-muted-foreground"> · dari tahap {{ stageName(card) }}</span>
                    </span>
                    <ApplicationMenu
                        v-if="!card.removed"
                        :name="card.name"
                        :stages="stages"
                        :card="card"
                        :allowed="can"
                        :href="pipelineRoutes.application(card.id)"
                        :busy="moving === card.id"
                        @move="(stage) => move(card, stage)"
                        @withdraw="withdraw(card)"
                    />
                </li>
            </ul>
        </section>
    </template>

    <ReasonDialog
        v-model:reason="form.reason"
        :asking="asking"
        :error="reasonError"
        :processing="form.processing"
        @confirm="confirm"
        @close="close"
    />
    <AddCandidateDialog
        v-if="can.add"
        v-model:open="adding"
        :tenant="tenant"
        :requisition="requisition.id"
        :choices="choices"
    />
    <StageDialog
        v-if="can.stages"
        v-model:open="arranging"
        :tenant="tenant"
        :requisition="requisition.id"
        :stages="stages"
    />
</template>
