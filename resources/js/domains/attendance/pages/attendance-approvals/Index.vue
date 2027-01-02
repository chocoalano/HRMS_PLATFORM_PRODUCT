<script setup lang="ts">
import { ClipboardCheckIcon, PaperclipIcon, UserRoundIcon } from '@lucide/vue';

import DecisionBar from '@/shared/components/feedback/DecisionBar.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { useDecision } from '@/shared/composables/useDecision';
import { formatDate, formatDay } from '@/shared/lib/format';
import { attendanceRoutes } from '../../api/routes';
import SwapSummary from '../../components/SwapSummary.vue';
import type { Correction, FlaggedPunch, Swap } from '../../types';

const props = defineProps<{ tenant: string; corrections: Correction[]; punches: FlaggedPunch[]; swaps: Swap[] }>();

const { deciding, notes, decide, refusalFor } = useDecision(props.tenant);

const guide = {
    id: 'persetujuan-absensi',
    tour: [
        {
            target: 'antrean',
            title: 'Belum ada antrean',
            text: 'Permintaan dari orang yang Anda setujui akan muncul di sini.',
        },
        {
            target: 'koreksi',
            title: 'Koreksi jam',
            text: 'Setujui atau tolak tiap pengajuan. Yang disetujui menjadi jam yang dipakai.',
        },
        {
            target: 'ditandai',
            title: 'Absen ditandai',
            text: 'Absen di luar lokasi atau di luar jadwal. Yang ditolak tidak dihitung.',
        },
        {
            target: 'tukar',
            title: 'Tukar shift',
            text: 'Sudah disetujui kedua karyawan. Setelah Anda setujui, jadwal keduanya langsung ditukar.',
        },
    ],
    steps: [
        'Di sini muncul permintaan dari orang yang Anda setujui. Permintaan Anda sendiri diputuskan orang lain.',
        'Koreksi yang disetujui menjadi jam yang dipakai; absen asli tetap tersimpan.',
        'Absen di luar lokasi, di luar jaringan kantor, di luar jadwal, akurasinya rendah, atau lokasinya dipalsukan perlu ditinjau; yang ditolak tidak dihitung.',
        'Menolak wajib disertai alasan. Karyawan diberi tahu hasilnya.',
    ],
};

const flags = (punch: FlaggedPunch) =>
    [
        punch.outside ? `Di luar radius (${punch.distance_m} m)` : null,
        punch.unscheduled ? 'Di luar jadwal' : null,
        punch.low_accuracy ? 'GPS kurang akurat' : null,
        punch.off_network ? 'Di luar jaringan kantor' : null,
        punch.mocked ? 'Lokasi palsu' : null,
        punch.face && punch.face.status !== 'matched' && punch.face.status !== 'not_checked' ? punch.face.words : null,
    ].filter((flag) => flag !== null);
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Persetujuan absensi"
        description="Koreksi, absen, dan tukar shift yang menunggu keputusan Anda."
    />

    <Empty data-tour="antrean" v-if="!corrections.length && !punches.length && !swaps.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><ClipboardCheckIcon /></EmptyMedia>
            <EmptyTitle>Tidak ada yang menunggu</EmptyTitle>
            <EmptyDescription>Permintaan baru dari tim Anda akan muncul di sini.</EmptyDescription>
        </EmptyHeader>
    </Empty>

    <div v-else class="grid items-start gap-6 xl:grid-cols-2">
        <Card data-tour="koreksi" v-if="corrections.length">
            <CardHeader>
                <h2 class="text-base font-medium">Koreksi jam ({{ corrections.length }})</h2>
            </CardHeader>
            <CardContent class="divide-y">
                <article v-for="one in corrections" :key="one.id" class="flex flex-col gap-2 py-4 first:pt-0">
                    <div>
                        <p class="font-medium break-words">{{ one.employee }}</p>
                        <p class="text-sm text-muted-foreground">
                            {{ formatDate(one.date) }} · {{ one.shift ?? 'Di luar jadwal' }}
                        </p>
                    </div>
                    <p class="text-sm">Masuk {{ one.clock_in ?? 'tetap' }} · Pulang {{ one.clock_out ?? 'tetap' }}</p>
                    <p class="text-sm break-words">{{ one.reason }}</p>
                    <Button v-if="one.evidence" as-child variant="link" size="sm" class="self-start px-0">
                        <a :href="attendanceRoutes.evidence(one.id)">
                            <PaperclipIcon aria-hidden="true" />
                            {{ one.evidence }}
                        </a>
                    </Button>
                    <DecisionBar
                        :id="`correction-note-${one.id}`"
                        placeholder="Catatan (wajib bila menolak)"
                        v-model:note="notes[attendanceRoutes.correction(one.id)]"
                        :busy="deciding === attendanceRoutes.correction(one.id)"
                        :error="refusalFor(attendanceRoutes.correction(one.id))"
                        @decide="decide(attendanceRoutes.correction(one.id), $event)"
                    />
                </article>
            </CardContent>
        </Card>

        <Card data-tour="tukar" v-if="swaps.length">
            <CardHeader>
                <h2 class="text-base font-medium">Tukar shift ({{ swaps.length }})</h2>
            </CardHeader>
            <CardContent class="divide-y">
                <article v-for="one in swaps" :key="one.id" class="flex flex-col gap-2 py-4 first:pt-0">
                    <SwapSummary :swap="one" />
                    <DecisionBar
                        :id="`swap-note-${one.id}`"
                        placeholder="Catatan (wajib bila menolak)"
                        v-model:note="notes[attendanceRoutes.swapDecision(one.id)]"
                        :busy="deciding === attendanceRoutes.swapDecision(one.id)"
                        :error="refusalFor(attendanceRoutes.swapDecision(one.id))"
                        @decide="decide(attendanceRoutes.swapDecision(one.id), $event)"
                    />
                </article>
            </CardContent>
        </Card>

        <Card data-tour="ditandai" v-if="punches.length">
            <CardHeader>
                <h2 class="text-base font-medium">Absen ditandai ({{ punches.length }})</h2>
            </CardHeader>
            <CardContent class="divide-y">
                <article v-for="one in punches" :key="one.id" class="flex flex-col gap-2 py-4 first:pt-0">
                    <div>
                        <p class="font-medium break-words">{{ one.employee }}</p>
                        <p class="text-sm text-muted-foreground">
                            {{ one.direction === 'in' ? 'Masuk' : 'Pulang' }} · {{ formatDay(one.at.slice(0, 10)) }}
                            {{ one.at.slice(11) }} · {{ one.site }}
                        </p>
                    </div>
                    <div class="flex flex-wrap gap-2">
                        <Badge v-for="flag in flags(one)" :key="flag" variant="outline">{{ flag }}</Badge>
                    </div>
                    <p v-if="one.ip || one.wifi" class="text-sm text-muted-foreground">
                        Jaringan: {{ [one.ip, one.wifi].filter(Boolean).join(' · ') }}
                    </p>
                    <p v-if="one.offline_sent" class="text-sm text-muted-foreground">
                        Dibuat tanpa sambungan, diterima {{ one.offline_sent }}. Jamnya dari perangkat karyawan.
                    </p>
                    <p v-if="one.reason" class="text-sm break-words">{{ one.reason }}</p>
                    <Button v-if="one.selfie" as-child variant="link" size="sm" class="self-start px-0">
                        <a :href="attendanceRoutes.selfie(one.id)" target="_blank" rel="noopener">
                            <UserRoundIcon aria-hidden="true" />
                            Lihat selfie (tercatat di audit)
                        </a>
                    </Button>
                    <DecisionBar
                        :id="`punch-note-${one.id}`"
                        placeholder="Catatan (wajib bila menolak)"
                        v-model:note="notes[attendanceRoutes.punchReview(one.id)]"
                        :busy="deciding === attendanceRoutes.punchReview(one.id)"
                        :error="refusalFor(attendanceRoutes.punchReview(one.id))"
                        @decide="decide(attendanceRoutes.punchReview(one.id), $event)"
                    />
                </article>
            </CardContent>
        </Card>
    </div>
</template>
