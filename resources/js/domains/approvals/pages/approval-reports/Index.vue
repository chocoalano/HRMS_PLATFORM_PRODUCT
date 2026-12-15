<script setup lang="ts">
import { computed } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDateTime, formatNumber } from '@/shared/lib/format';
import { subjectLabels } from '../../schemas/labels';
import type { ApprovalReport } from '../../types';

const props = defineProps<{ report: ApprovalReport; days: number }>();

const ages = computed(() =>
    ['Kurang dari 1 hari', '1–2 hari', '3–6 hari', '7 hari atau lebih'].map((label, place) => ({
        label,
        count: props.report.ages[place],
    })),
);

const guide = {
    id: 'laporan-persetujuan',
    tour: [
        { target: 'umur', title: 'Yang menunggu', text: 'Berapa lama pengajuan sudah menunggu keputusan.' },
        { target: 'antrean', title: 'Antrean', text: 'Siapa memegang berapa, dan berapa yang lewat batas.' },
        { target: 'waktu', title: 'Waktu keputusan', text: 'Bandingkan hasil tiap versi aturan.' },
    ],
    steps: [
        'Antrean HR berarti tidak ada atasan yang bisa memutuskan. Lengkapi garis pelaporan bila sering terjadi.',
        'Putuskan yang menunggu lewat Kotak persetujuan.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Laporan persetujuan"
        :description="`Cuti dan lembur yang menunggu, dan yang diajukan ${days} hari terakhir.`"
    />

    <div class="flex flex-col gap-6">
        <Card data-tour="umur">
            <CardHeader>
                <h2 class="text-base font-medium">{{ `${report.pending} menunggu` }}</h2>
                <CardDescription>Menurut lama menunggu.</CardDescription>
            </CardHeader>
            <CardContent>
                <dl class="grid gap-3 sm:grid-cols-4">
                    <div v-for="age in ages" :key="age.label" class="rounded-lg border p-3">
                        <dt class="text-sm text-muted-foreground">{{ age.label }}</dt>
                        <dd class="text-2xl font-medium">{{ age.count }}</dd>
                    </div>
                </dl>
            </CardContent>
        </Card>

        <Card data-tour="antrean">
            <CardHeader>
                <h2 class="text-base font-medium">Antrean per pemberi persetujuan</h2>
            </CardHeader>
            <CardContent>
                <p v-if="!report.queues.length" class="text-sm text-muted-foreground">
                    Tidak ada pengajuan yang menunggu.
                </p>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Di tangan</TableHead>
                            <TableHead class="text-right">Menunggu</TableHead>
                            <TableHead class="text-right">Lewat batas</TableHead>
                            <TableHead class="text-right">Paling lama</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="queue in report.queues" :key="queue.approver ?? 'hr'">
                            <TableCell class="font-medium">{{ queue.approver ?? 'HR' }}</TableCell>
                            <TableCell class="text-right">{{ queue.waiting }}</TableCell>
                            <TableCell class="text-right">
                                <Badge v-if="queue.overdue" variant="destructive">{{ queue.overdue }}</Badge>
                                <span v-else>0</span>
                            </TableCell>
                            <TableCell class="text-right">{{ `${queue.oldest_days} hari` }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card v-if="report.unowned.length">
            <CardHeader>
                <h2 class="text-base font-medium">Tanpa atasan yang bisa memutuskan</h2>
                <CardDescription>Giliran ini jatuh ke HR.</CardDescription>
            </CardHeader>
            <CardContent>
                <ul class="divide-y text-sm">
                    <li v-for="(one, place) in report.unowned" :key="place" class="py-2">
                        <p class="font-medium break-words">{{ one.who }}</p>
                        <p class="break-words">{{ one.title }}</p>
                        <p class="text-muted-foreground">{{ `Diajukan ${formatDateTime(one.asked_at)}` }}</p>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card data-tour="waktu">
            <CardHeader>
                <h2 class="text-base font-medium">Waktu keputusan per versi aturan</h2>
                <CardDescription>Rata-rata dari diajukan sampai keputusan terakhir.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!report.speed.length" class="text-sm text-muted-foreground">Belum ada yang diputuskan.</p>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Jenis</TableHead>
                            <TableHead>Aturan</TableHead>
                            <TableHead class="text-right">Diputuskan</TableHead>
                            <TableHead class="text-right">Rata-rata</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="row in report.speed" :key="`${row.subject}-${row.version}`">
                            <TableCell class="font-medium">{{ subjectLabels[row.subject] }}</TableCell>
                            <TableCell>
                                {{ row.version ? `Aturan versi ${row.version}` : 'Aturan bawaan' }}
                            </TableCell>
                            <TableCell class="text-right">{{ row.decided }}</TableCell>
                            <TableCell class="text-right">{{ `${formatNumber(row.average_hours)} jam` }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Diputuskan pengganti</h2>
                <CardDescription>Giliran yang dijalankan lewat delegasi.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!report.delegated.length" class="text-sm text-muted-foreground">
                    Belum ada keputusan lewat delegasi.
                </p>
                <ul v-else class="divide-y text-sm">
                    <li v-for="(one, place) in report.delegated" :key="place" class="py-2">
                        <p class="font-medium break-words">{{ `${one.who}: ${one.title}` }}</p>
                        <p class="text-muted-foreground">
                            {{ `${one.approver}, menggantikan ${one.standing_in_for}` }}
                        </p>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Alasan penolakan</h2>
                <CardDescription>Yang terbaru di atas.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!report.rejections.length" class="text-sm text-muted-foreground">Belum ada penolakan.</p>
                <ul v-else class="divide-y text-sm">
                    <li v-for="(one, place) in report.rejections" :key="place" class="py-2">
                        <p class="font-medium break-words">{{ `${one.who}: ${one.title}` }}</p>
                        <p class="break-words">{{ one.note ?? 'Tanpa keterangan' }}</p>
                        <p v-if="one.at" class="text-muted-foreground">{{ formatDateTime(one.at) }}</p>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
