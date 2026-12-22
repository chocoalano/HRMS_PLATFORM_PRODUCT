<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { KanbanIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import { describeProgress } from '@/domains/approvals';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import DecisionBar from '@/shared/components/feedback/DecisionBar.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Textarea } from '@/shared/components/ui/textarea';
import { useDecision } from '@/shared/composables/useDecision';
import { formatDate, formatDateTime } from '@/shared/lib/format';
import { pipelineRoutes } from '../../api/pipeline';
import { requisitionRoutes } from '../../api/requisitions';
import ChannelPostsCard from '../../components/ChannelPostsCard.vue';
import RemainingCard from '../../components/RemainingCard.vue';
import RequisitionForm from '../../components/RequisitionForm.vue';
import { useRequisitionActions } from '../../composables/useRequisitions';
import { filledOf, reasonLabels, salaryRange, statusLabels, statusVariant } from '../../schemas/labels';
import type { Allowed, ChannelPost, Department, Requisition } from '../../types/requisition';

const props = defineProps<{
    tenant: string;
    requisition: Requisition;
    departments: Department[];
    today: string;
    can: Allowed;
    /** Empty for whoever does not recruit, as is `remaining`. */
    posts: ChannelPost[];
    remaining: number;
}>();

const editing = ref(false);
const { submission, status, asking, submit, move, refusal } = useRequisitionActions(props.tenant);
const { form: decision, deciding, notes, decide, refusalFor } = useDecision(props.tenant);
const address = computed(() => requisitionRoutes.decision(props.requisition.id));
const note = computed({
    get: () => notes.value[address.value] ?? '',
    set: (value: string) => (notes.value[address.value] = value),
});
const errorsOf = (errors: object) => errors as Record<string, string | undefined>;
const acts = computed(() =>
    Object.entries(props.can).some(
        ([name, allowed]) => !['decide', 'pipeline', 'post', 'end_remaining'].includes(name) && allowed,
    ),
);

const facts = computed(() => {
    const one = props.requisition;

    return [
        { label: 'Nomor', value: one.number },
        { label: 'Pengaju', value: one.requester },
        { label: 'Posisi', value: one.position_title },
        { label: 'Departemen', value: one.department ?? 'Tidak ditentukan' },
        { label: 'Jumlah', value: filledOf(one) },
        { label: 'Gaji kotor per bulan, per orang', value: salaryRange(one.salary_min, one.salary_max) },
        { label: 'Tanggal target', value: formatDate(one.target_date) },
        {
            label: 'Alasan',
            value: one.reason_note ? `${reasonLabels[one.reason]}: ${one.reason_note}` : reasonLabels[one.reason],
        },
    ];
});

const history = computed(() => {
    const one = props.requisition;

    return [
        { label: 'Dibuat', value: formatDateTime(one.created_at) },
        ...(one.decided_at
            ? [
                  {
                      label: 'Diputuskan',
                      value: `${formatDateTime(one.decided_at)}${one.decision_note ? `: ${one.decision_note}` : ''}`,
                  },
              ]
            : []),
        ...(one.opened_at ? [{ label: 'Dibuka', value: formatDateTime(one.opened_at) }] : []),
        ...(one.closed_at
            ? [{ label: 'Ditutup', value: `${formatDateTime(one.closed_at)}: ${one.close_reason ?? ''}` }]
            : []),
    ];
});

const guide = computed(() => ({
    id: 'requisition',
    tour: [
        { target: 'rincian', title: 'Isi permintaan', text: 'Posisi, jumlah orang, rentang gaji, dan alasannya.' },
        {
            target: 'persetujuan',
            title: 'Persetujuan',
            text: 'Sampai mana keputusannya. Bila giliran Anda, setujui atau tolak di sini.',
        },
        {
            target: 'tindakan',
            title: 'Langkah berikutnya',
            text: 'Hanya tindakan yang boleh Anda lakukan pada status ini yang tampil.',
        },
        {
            target: 'pipeline',
            title: 'Pipeline',
            text: 'Kandidat untuk permintaan ini, tahap demi tahap.',
        },
        {
            target: 'publikasi',
            title: 'Publikasi lowongan',
            text: 'Catat di mana lowongan ini dipasang, sebagai riwayat saja.',
        },
        {
            target: 'sisa-lamaran',
            title: 'Sisa lamaran',
            text: 'Lamaran yang belum selesai setelah permintaan ditutup, bisa diakhiri sekaligus.',
        },
    ],
    steps: [
        'Draf bisa diubah lalu diajukan. Setelah diajukan, isinya tetap; batalkan selama masih menunggu bila keliru.',
        ...(props.can.open || props.can.close
            ? [
                  'Permintaan yang disetujui dibuka agar rekrutmen berjalan, bisa ditahan, dilanjutkan, atau ditutup dengan alasan.',
              ]
            : []),
        ...(props.can.headcount
            ? [
                  'Jumlah orang hanya bisa dikurangi, tidak di bawah yang sudah dipekerjakan. Tambahan perlu permintaan baru.',
              ]
            : []),
        ...(props.can.decide ? ['Menolak butuh alasan, yang terlihat oleh pengaju.'] : []),
        ...(props.can.post ? ['Catat publikasi hanya sebagai riwayat; aplikasi tidak memasang lowongan.'] : []),
        ...(props.can.end_remaining
            ? ['Akhiri lamaran yang masih berjalan supaya masa simpan data kandidatnya mulai dihitung.']
            : []),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="requisition.title"
        :head-title="requisition.number"
        :back="{ href: requisitionRoutes.page, label: 'Permintaan tenaga kerja' }"
    >
        <template #actions>
            <Badge :variant="statusVariant(requisition.status)">{{ statusLabels[requisition.status] }}</Badge>
            <Button v-if="can.pipeline" as-child variant="outline" data-tour="pipeline">
                <Link :href="pipelineRoutes.board(requisition.id)">
                    <KanbanIcon aria-hidden="true" />
                    Papan pipeline
                </Link>
            </Button>
        </template>
    </PageHeader>

    <Notice v-if="refusal() && !asking" tone="danger" class="mb-6">{{ refusal() }}</Notice>

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <Card data-tour="rincian">
            <CardHeader>
                <h2 class="text-base font-medium">Isi permintaan</h2>
            </CardHeader>
            <CardContent>
                <dl class="grid gap-x-6 gap-y-3 text-sm sm:grid-cols-2">
                    <div v-for="fact in facts" :key="fact.label" class="min-w-0">
                        <dt class="text-muted-foreground">{{ fact.label }}</dt>
                        <dd class="font-medium break-words">{{ fact.value }}</dd>
                    </div>
                </dl>
            </CardContent>
        </Card>

        <div class="flex flex-col gap-6">
            <Card data-tour="persetujuan">
                <CardHeader>
                    <h2 class="text-base font-medium">Persetujuan</h2>
                    <CardDescription>
                        {{
                            requisition.progress
                                ? describeProgress(requisition.progress)
                                : requisition.status === 'draft'
                                  ? 'Belum diajukan.'
                                  : 'Tidak pernah diajukan.'
                        }}
                    </CardDescription>
                </CardHeader>
                <CardContent class="flex flex-col gap-3">
                    <DecisionBar
                        v-if="can.decide"
                        id="rq-decision"
                        v-model:note="note"
                        :busy="deciding === address || decision.processing"
                        :error="refusalFor(address)"
                        @decide="(approved) => decide(address, approved, can.decide ?? 1)"
                    />
                    <dl class="flex flex-col gap-2 text-sm">
                        <div v-for="line in history" :key="line.label">
                            <dt class="text-muted-foreground">{{ line.label }}</dt>
                            <dd class="break-words">{{ line.value }}</dd>
                        </div>
                    </dl>
                </CardContent>
            </Card>

            <Card v-if="acts" data-tour="tindakan">
                <CardHeader>
                    <h2 class="text-base font-medium">Tindakan</h2>
                </CardHeader>
                <CardContent class="flex flex-wrap gap-2">
                    <ConfirmDialog
                        v-if="can.submit"
                        :open="asking === 'submit'"
                        title="Ajukan permintaan ini?"
                        description="Setelah diajukan, isinya tidak bisa diubah lagi."
                        confirm-label="Ajukan"
                        :processing="submission.processing"
                        @update:open="asking = $event ? 'submit' : null"
                        @confirm="submit(requisition.id)"
                    >
                        <template #trigger><Button>Ajukan</Button></template>
                    </ConfirmDialog>
                    <Button v-if="can.edit" variant="outline" @click="editing = true">Ubah draf</Button>
                    <ConfirmDialog
                        v-if="can.open"
                        :open="asking === 'open'"
                        title="Buka rekrutmen?"
                        description="Permintaan ini terlihat oleh tim rekrutmen sebagai lowongan yang berjalan."
                        confirm-label="Buka"
                        :processing="status.processing"
                        @update:open="asking = $event ? 'open' : null"
                        @confirm="move(requisition.id, 'open')"
                    >
                        <template #trigger><Button>Buka rekrutmen</Button></template>
                    </ConfirmDialog>
                    <Button
                        v-if="can.hold"
                        variant="outline"
                        :disabled="status.processing"
                        @click="move(requisition.id, 'hold')"
                    >
                        Tahan
                    </Button>
                    <Button v-if="can.resume" :disabled="status.processing" @click="move(requisition.id, 'resume')">
                        Lanjutkan
                    </Button>
                    <ConfirmDialog
                        v-if="can.headcount"
                        :open="asking === 'headcount'"
                        title="Kurangi jumlah orang"
                        :description="`Sekarang ${requisition.headcount} orang, ${requisition.hired_count} sudah dipekerjakan.`"
                        confirm-label="Simpan"
                        :processing="status.processing"
                        @update:open="asking = $event ? 'headcount' : null"
                        @confirm="move(requisition.id, 'headcount')"
                    >
                        <template #trigger><Button variant="outline">Ubah jumlah</Button></template>
                        <FormField
                            id="rq-new-headcount"
                            v-slot="field"
                            label="Jumlah orang"
                            :error="errorsOf(status.errors).headcount"
                            required
                        >
                            <Input
                                id="rq-new-headcount"
                                v-model="status.headcount"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </ConfirmDialog>
                    <ConfirmDialog
                        v-if="can.close"
                        :open="asking === 'close'"
                        title="Tutup permintaan?"
                        description="Rekrutmen untuk permintaan ini berhenti. Tulis alasannya."
                        confirm-label="Tutup"
                        :processing="status.processing"
                        destructive
                        @update:open="asking = $event ? 'close' : null"
                        @confirm="move(requisition.id, 'close')"
                    >
                        <template #trigger><Button variant="outline">Tutup</Button></template>
                        <FormField
                            id="rq-close-reason"
                            v-slot="field"
                            label="Alasan penutupan"
                            :error="errorsOf(status.errors).reason"
                            required
                        >
                            <Textarea
                                id="rq-close-reason"
                                v-model="status.reason"
                                maxlength="500"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </ConfirmDialog>
                    <ConfirmDialog
                        v-if="can.cancel"
                        :open="asking === 'cancel'"
                        title="Batalkan permintaan?"
                        description="Permintaan tidak bisa dipakai lagi. Buat yang baru bila masih diperlukan."
                        confirm-label="Batalkan permintaan"
                        :processing="status.processing"
                        destructive
                        @update:open="asking = $event ? 'cancel' : null"
                        @confirm="move(requisition.id, 'cancel')"
                    >
                        <template #trigger><Button variant="outline">Batalkan</Button></template>
                    </ConfirmDialog>
                </CardContent>
            </Card>
            <RemainingCard
                v-if="can.end_remaining"
                :tenant="tenant"
                :today="today"
                :requisition="requisition.id"
                :remaining="remaining"
            />

            <ChannelPostsCard
                v-if="can.post"
                :tenant="tenant"
                :today="today"
                :requisition="requisition.id"
                :posts="posts"
            />
        </div>
    </div>

    <RequisitionForm
        v-if="can.edit"
        v-model:open="editing"
        :tenant="tenant"
        :today="today"
        :departments="departments"
        :requisition="requisition"
    />
</template>
