<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { InboxIcon, PaperclipIcon } from '@lucide/vue';
import { computed } from 'vue';

import DecisionBar from '@/shared/components/feedback/DecisionBar.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { useDecision } from '@/shared/composables/useDecision';
import { formatDateTime } from '@/shared/lib/format';
import { approvalRoutes } from '../../api/routes';
import LimitForm from '../../components/LimitForm.vue';
import RuleForm from '../../components/RuleForm.vue';
import TurnContext from '../../components/TurnContext.vue';
import { subjectLabels } from '../../schemas/labels';
import type { Limit, Rule, Waiting } from '../../types';

const props = withDefaults(defineProps<{ tenant: string; waiting: Waiting[]; rules: Rule[]; limits?: Limit[] }>(), {
    limits: () => [],
});

const { deciding, notes, amounts, decide, refusalFor } = useDecision(props.tenant);

const guide = computed(() => ({
    id: 'kotak-persetujuan',
    tour: [
        {
            target: 'antrean',
            title: 'Yang menunggu Anda',
            text: 'Pengajuan cuti, lembur, reimbursement, kasbon, permintaan tenaga kerja, dan offer di atas anggaran yang saat ini giliran Anda. Yang paling lama menunggu ada di atas.',
        },
        {
            target: 'aturan',
            title: 'Aturan persetujuan',
            text: 'Tingkat atasan, penyetuju tambahan, batas waktu tiap giliran, dan yang terjadi bila terlewat.',
        },
        {
            target: 'batas',
            title: 'Batas waktu antrean lain',
            text: 'Berapa lama koreksi, tukar shift, dan perubahan data boleh menunggu sebelum diingatkan.',
        },
    ],
    steps: [
        'Pengajuan muncul di sini saat giliran Anda memutuskan. Pengajuan Anda sendiri diputuskan orang lain.',
        'Baca pemeriksaan dan riwayat sebelum memutuskan. Yang bertanda Perlu dicek bukan berarti ditolak.',
        'Menolak wajib disertai alasan; pengaju membacanya.',
        'Pada klaim reimbursement Anda boleh menyetujui jumlah yang lebih kecil: isi jumlahnya dan tulis alasannya. Dikosongkan, klaim disetujui sebesar yang diajukan.',
        ...(props.rules.length
            ? [
                  'Atur tingkat, penyetuju tambahan, dan batas waktu per jenis. Berlaku untuk pengajuan yang dibuat sesudahnya.',
              ]
            : []),
        ...(props.limits.length
            ? ['Isi jam pada antrean lain agar pemutusnya diingatkan. Tidak ada yang disetujui otomatis di sana.']
            : []),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Kotak persetujuan"
        description="Pengajuan cuti, lembur, reimbursement, kasbon, permintaan tenaga kerja, dan offer yang menunggu keputusan Anda."
    >
        <template v-if="rules.length" #actions>
            <Button as-child variant="outline">
                <Link :href="approvalRoutes.reports">Laporan persetujuan</Link>
            </Button>
        </template>
    </PageHeader>

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <div data-tour="antrean" class="min-w-0">
            <Empty v-if="!waiting.length" class="border">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><InboxIcon /></EmptyMedia>
                    <EmptyTitle>Tidak ada yang menunggu</EmptyTitle>
                    <EmptyDescription>Pengajuan baru muncul di sini dan di lonceng notifikasi.</EmptyDescription>
                </EmptyHeader>
            </Empty>

            <Card v-else>
                <CardHeader>
                    <h2 class="text-base font-medium">Menunggu keputusan ({{ waiting.length }})</h2>
                </CardHeader>
                <CardContent class="divide-y">
                    <article v-for="one in waiting" :key="one.id" class="flex flex-col gap-2 py-4 first:pt-0">
                        <div class="flex flex-wrap items-center gap-2">
                            <Badge variant="secondary">{{ subjectLabels[one.subject] }}</Badge>
                            <p class="font-medium break-words">{{ one.who }}</p>
                            <Badge v-if="one.levels > 1" variant="outline">
                                Tingkat {{ one.level }} dari {{ one.levels }}
                            </Badge>
                        </div>
                        <p class="text-sm break-words">{{ one.title }}</p>
                        <p class="text-sm break-words text-muted-foreground">{{ one.detail }}</p>
                        <div class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                            <span>Diajukan {{ formatDateTime(one.asked_at) }}</span>
                            <span v-if="one.due_at">Batas {{ formatDateTime(one.due_at) }}</span>
                            <Badge v-if="one.overdue" variant="destructive">Lewat batas</Badge>
                        </div>
                        <Button v-if="one.evidence_url" as-child variant="link" size="sm" class="self-start px-0">
                            <a :href="one.evidence_url">
                                <PaperclipIcon aria-hidden="true" />
                                Lihat lampiran (tercatat di audit)
                            </a>
                        </Button>
                        <TurnContext :waiting="one" />
                        <DecisionBar
                            :id="`approval-note-${one.id}`"
                            v-model:note="notes[one.decide_url]"
                            v-model:amount="amounts[one.decide_url]"
                            :adjustable="one.adjustable"
                            :placeholder="
                                one.adjustable
                                    ? 'Catatan (wajib bila menolak atau menyetujui lebih kecil)'
                                    : 'Catatan (wajib bila menolak)'
                            "
                            :busy="deciding === one.decide_url"
                            :error="refusalFor(one.decide_url)"
                            @decide="decide(one.decide_url, $event, one.level)"
                        />
                    </article>
                </CardContent>
            </Card>
        </div>

        <div v-if="rules.length || limits.length" class="flex min-w-0 flex-col gap-6">
            <Card v-if="rules.length" data-tour="aturan">
                <CardHeader>
                    <h2 class="text-base font-medium">Aturan persetujuan</h2>
                    <CardDescription>Siapa yang menyetujui dan berapa lama.</CardDescription>
                </CardHeader>
                <CardContent class="flex flex-col divide-y">
                    <RuleForm
                        v-for="one in rules"
                        :key="one.subject"
                        class="py-4 first:pt-0"
                        :tenant="tenant"
                        :rule="one"
                    />
                </CardContent>
            </Card>

            <Card v-if="limits.length" data-tour="batas">
                <CardHeader>
                    <h2 class="text-base font-medium">Batas waktu antrean lain</h2>
                    <CardDescription>
                        Pengingat dikirim di separuh waktu dan sekali lagi saat terlewat. Kosongkan bila tidak dibatasi.
                    </CardDescription>
                </CardHeader>
                <CardContent class="flex flex-col gap-4">
                    <LimitForm v-for="one in limits" :key="one.queue" :tenant="tenant" :limit="one" />
                </CardContent>
            </Card>
        </div>
    </div>
</template>
