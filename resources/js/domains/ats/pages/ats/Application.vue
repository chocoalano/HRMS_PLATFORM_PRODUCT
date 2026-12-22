<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { CalendarPlusIcon, DownloadIcon, ListChecksIcon, UserRoundCheckIcon, UserRoundIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { candidateRoutes } from '../../api/candidates';
import { onboardingRoutes } from '../../api/onboarding';
import { pipelineRoutes } from '../../api/pipeline';
import ApplicationMenu from '../../components/ApplicationMenu.vue';
import InterviewDialog from '../../components/InterviewDialog.vue';
import InterviewsCard from '../../components/InterviewsCard.vue';
import OffersCard from '../../components/OffersCard.vue';
import ReasonDialog from '../../components/ReasonDialog.vue';
import { useMoves } from '../../composables/usePipeline';
import {
    applicationStatusLabels,
    applicationStatusVariant,
    historySentence,
    pipelineNotice,
    stillRuns,
} from '../../schemas/pipeline';
import type { Offer, OfferPanel } from '../../types/offer';
import type {
    Applicant,
    ApplicationAllowed,
    ApplicationDetail,
    HistoryEntry,
    Interview,
    Panelist,
    PipelineRequisition,
    Scorecard,
    Stage,
} from '../../types/pipeline';

const props = defineProps<{
    tenant: string;
    application: ApplicationDetail;
    candidate: Applicant;
    requisition: PipelineRequisition;
    stages: Stage[];
    history: HistoryEntry[];
    interviews: Interview[];
    scorecards: Scorecard[];
    hidden_scores: number;
    panel: Panelist[];
    can: ApplicationAllowed;
    /** Both null for whoever may not know what is paid, such as an evaluator. */
    offers: Offer[] | null;
    offering: OfferPanel | null;
    /** For recruitment's keeper, from the hired stage; `id` is set once they are an employee. */
    conversion?: { id: number | null } | null;
}>();

const scheduling = ref(false);
const { form, asking, moving, refusal, reasonError, move, withdraw, confirm, close } = useMoves(props.tenant);
const movable = computed(() => ({
    id: props.application.id,
    version: props.application.version,
    name: props.candidate.name,
}));
const back = computed(() =>
    props.can.recruit
        ? { href: pipelineRoutes.board(props.requisition.id), label: 'Pipeline' }
        : { href: pipelineRoutes.myInterviews, label: 'Wawancara saya' },
);
const notice = computed(() =>
    props.can.recruit ? pipelineNotice(props.requisition.status, stillRuns(props.application.status) ? 1 : 0) : null,
);
const newestFirst = computed(() => [...props.history].reverse());

const guide = computed(() => ({
    id: 'ats-application',
    tour: [
        { target: 'status', title: 'Posisi lamaran', text: 'Tahap dan status lamaran ini sekarang.' },
        {
            target: 'offer',
            title: 'Offer',
            text: 'Tawaran gaji dan surat, persetujuannya, pengiriman, dan jawaban kandidat.',
        },
        {
            target: 'wawancara',
            title: 'Wawancara',
            text: 'Jadwal, pewawancara, dan undangan kalender. Pewawancara mengisi penilaiannya di sini.',
        },
        {
            target: 'penilaian',
            title: 'Penilaian',
            text: 'Skor berbobot dari 100. Skor orang lain tersembunyi sampai milik Anda terkirim.',
        },
        { target: 'riwayat', title: 'Riwayat', text: 'Setiap perpindahan tahap, kapan terjadinya.' },
    ],
    steps: [
        ...(props.can.recruit
            ? [
                  'Pindahkan kandidat dengan tombol Pindahkan. Menolak butuh alasan.',
                  'Jadwalkan wawancara, lalu unduh undangan .ics dan kirim sendiri dari kalender Anda bila perlu.',
              ]
            : ['Halaman ini hanya berisi yang Anda perlukan untuk mewawancarai; kontak kandidat tidak ditampilkan.']),
        ...(props.candidate.shared_cv ? ['CV tanpa kontak bisa diunduh di atas. Setiap unduhan tercatat.'] : []),
        ...(props.offers
            ? [
                  'Buat offer dari templat surat. Gaji di atas maksimum permintaan harus disetujui dulu.',
                  'Setelah dikirim, unduh PDF-nya, teruskan sendiri ke kandidat, lalu catat jawabannya.',
              ]
            : []),
        ...(props.conversion && props.conversion.id === null
            ? ['Kandidat sudah di tahap Hired. Tombol Jadikan karyawan membuat data karyawan dan tugas onboarding.']
            : []),
        'Penilaian dikirim sekali dan tidak bisa diubah.',
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="candidate.name"
        :description="`${requisition.position_title} · ${requisition.number}`"
        :back="back"
    >
        <template #actions>
            <Button v-if="candidate.shared_cv" as-child variant="outline">
                <a :href="pipelineRoutes.sharedCv(application.id)" download>
                    <DownloadIcon aria-hidden="true" />
                    CV tanpa kontak
                </a>
            </Button>
            <Button v-if="candidate.id !== null" as-child variant="outline">
                <Link :href="candidateRoutes.candidate(candidate.id)">
                    <UserRoundIcon aria-hidden="true" />
                    Data kandidat
                </Link>
            </Button>
            <ApplicationMenu
                v-if="can.recruit"
                labelled
                :name="candidate.name"
                :stages="stages"
                :card="application"
                :allowed="can"
                :busy="moving === application.id"
                @move="(stage) => move(movable, stage)"
                @withdraw="withdraw(movable)"
            />
            <Button v-if="conversion && conversion.id === null" as-child>
                <Link :href="onboardingRoutes.conversion(application.id)">
                    <UserRoundCheckIcon aria-hidden="true" />
                    Jadikan karyawan
                </Link>
            </Button>
            <Button v-else-if="conversion && conversion.id !== null" as-child variant="outline">
                <Link :href="onboardingRoutes.employee(conversion.id)">
                    <ListChecksIcon aria-hidden="true" />
                    Onboarding
                </Link>
            </Button>
            <Button v-if="can.schedule" @click="scheduling = true">
                <CalendarPlusIcon aria-hidden="true" />
                Jadwalkan wawancara
            </Button>
        </template>
    </PageHeader>

    <div data-tour="status" class="mb-4 flex flex-wrap items-center gap-2">
        <Badge variant="outline">Tahap {{ application.stage }}</Badge>
        <Badge :variant="applicationStatusVariant(application.status)">
            {{ applicationStatusLabels[application.status] }}
        </Badge>
        <Badge v-if="!candidate.consent_covers" variant="destructive">Persetujuan data tidak berlaku</Badge>
    </div>

    <Notice v-if="notice" tone="warning" class="mb-4">{{ notice }}</Notice>
    <Notice v-if="refusal" tone="danger" class="mb-4">{{ refusal }}</Notice>

    <OffersCard
        v-if="offers && offering"
        class="mb-4"
        :tenant="tenant"
        :application="application.id"
        :candidate="candidate.name"
        :position="requisition.position_title"
        :offers="offers"
        :panel="offering"
    />

    <div class="grid items-start gap-4 lg:grid-cols-2">
        <InterviewsCard :tenant="tenant" :interviews="interviews" />

        <div class="flex min-w-0 flex-col gap-4">
            <Card data-tour="penilaian">
                <CardHeader>
                    <h2 class="text-base font-medium">Penilaian</h2>
                    <CardDescription>Rata-rata berbobot dari skor 1 sampai 5, dinyatakan dari 100.</CardDescription>
                </CardHeader>
                <CardContent class="flex flex-col gap-3">
                    <Notice v-if="hidden_scores" tone="info">
                        {{ hidden_scores }} penilaian lain tampil setelah Anda mengirim penilaian untuk setiap wawancara
                        yang Anda ikuti.
                    </Notice>
                    <p v-if="!scorecards.length && !hidden_scores" class="text-sm text-muted-foreground">
                        Belum ada penilaian.
                    </p>
                    <ul v-if="scorecards.length" class="divide-y">
                        <li
                            v-for="one in scorecards"
                            :key="one.id"
                            class="flex flex-col gap-1 py-3 first:pt-0 last:pb-0"
                        >
                            <span class="flex flex-wrap items-center justify-between gap-2 text-sm">
                                <span class="min-w-0 font-medium break-words">
                                    {{ one.evaluator
                                    }}<span v-if="one.mine" class="text-muted-foreground"> (Anda)</span>
                                </span>
                                <Badge>{{ one.total }} dari 100</Badge>
                            </span>
                            <span class="text-sm break-words text-muted-foreground">
                                {{ one.scores.map((score) => `${score.name} ${score.score}/5`).join(' · ') }}
                            </span>
                            <p v-if="one.note" class="text-sm break-words whitespace-pre-line">{{ one.note }}</p>
                            <span class="text-xs text-muted-foreground">Dikirim {{ one.submitted_at }}</span>
                        </li>
                    </ul>
                </CardContent>
            </Card>

            <Card data-tour="riwayat">
                <CardHeader>
                    <h2 class="text-base font-medium">Riwayat tahap</h2>
                </CardHeader>
                <CardContent>
                    <ol class="divide-y">
                        <li v-for="one in newestFirst" :key="one.id" class="py-2 text-sm first:pt-0 last:pb-0">
                            <p class="font-medium break-words">{{ historySentence(one) }}</p>
                            <p class="text-muted-foreground">
                                {{ one.at }}<template v-if="one.by"> · {{ one.by }}</template>
                            </p>
                            <p v-if="one.reason" class="break-words">Alasan: {{ one.reason }}</p>
                        </li>
                    </ol>
                </CardContent>
            </Card>
        </div>
    </div>

    <ReasonDialog
        v-model:reason="form.reason"
        :asking="asking"
        :error="reasonError"
        :processing="form.processing"
        @confirm="confirm"
        @close="close"
    />
    <InterviewDialog
        v-if="can.schedule"
        v-model:open="scheduling"
        :tenant="tenant"
        :application="application.id"
        :candidate="candidate.name"
        :panel="panel"
    />
</template>
