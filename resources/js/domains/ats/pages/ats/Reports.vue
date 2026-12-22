<script setup lang="ts">
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { formatNumber, formatRupiah } from '@/shared/lib/format';
import { reportRoutes } from '../../api/reports';
import ReportTable from '../../components/ReportTable.vue';
import SourceCostsCard from '../../components/SourceCostsCard.vue';
import { usePeriod } from '../../composables/useReports';
import { sourceLabels } from '../../schemas/labels';
import { taskGroupLabels, taskKindLabels } from '../../schemas/onboarding';
import { daysShown } from '../../schemas/report';
import type { Funnel, Report, ReportSection, SourceCost } from '../../types/report';

const props = defineProps<{
    tenant: string;
    from: string;
    to: string;
    today: string;
    funnel: Funnel;
    /** Null for whoever only recruits. */
    report: Report | null;
    costs: SourceCost[];
}>();

const { period, show } = usePeriod(() => ({ from: props.from, to: props.to }));
const file = (section: ReportSection) => reportRoutes.file(section, props.from, props.to);

const answered = (offers: Report['offers']) => offers.accepted + offers.declined + offers.expired + offers.no_response;

const tiles = computed(() => {
    const tiles = [{ label: 'Lamaran pada periode', value: formatNumber(props.funnel.applications) }];
    const report = props.report;
    if (!report) return tiles;

    return [
        ...tiles,
        { label: 'Menjadi karyawan', value: formatNumber(report.time_to_hire.hires) },
        { label: 'Rata-rata sejak dibuka sampai diterima', value: daysShown(report.time_to_hire.days_from_opening) },
        {
            label: 'Penerimaan offer',
            value: answered(report.offers) ? `${report.offers.acceptance}%` : '-',
        },
    ];
});

const funnelRows = computed(() =>
    props.funnel.stages.map((one) => [one.name, one.reached, one.rejected, one.withdrawn, `${one.drop_off}%`]),
);

const sections = computed(() => {
    const report = props.report;
    if (!report) return [];
    const offers = report.offers;

    return [
        {
            section: 'sources' as const,
            title: 'Sumber kandidat',
            description: 'Lamaran pada periode ini, berapa yang menjadi karyawan, dan biayanya.',
            columns: ['Sumber', 'Lamaran', 'Diterima', 'Konversi', 'Biaya', 'Per karyawan'],
            rows: report.sources.map((one) => [
                sourceLabels[one.source],
                one.applications,
                one.hired,
                `${one.conversion}%`,
                formatRupiah(one.cost),
                one.cost_per_hire === null ? '-' : formatRupiah(one.cost_per_hire),
            ]),
            empty: 'Belum ada lamaran atau biaya pada periode ini.',
        },
        {
            section: 'time-to-hire' as const,
            title: 'Waktu merekrut',
            description: 'Rata-rata hari per permintaan, untuk yang menjadi karyawan pada periode ini.',
            columns: ['Permintaan', 'Diterima', 'Sejak dibuka', 'Sejak melamar'],
            rows: report.time_to_hire.lines.map((one) => [
                `${one.number} · ${one.title}`,
                one.hires,
                daysShown(one.days_from_opening),
                daysShown(one.days_from_application),
            ]),
            empty: 'Belum ada yang menjadi karyawan pada periode ini.',
        },
        {
            section: 'ageing' as const,
            title: 'Umur pipeline',
            description: 'Lamaran yang masih berjalan sekarang, menurut tahapnya.',
            columns: ['Tahap', 'Lamaran', 'Rata-rata hari', 'Terlama'],
            rows: report.stage_ages.map((one) => [one.name, one.running, one.average_days, one.oldest_days]),
            empty: 'Tidak ada lamaran yang berjalan.',
        },
        {
            section: 'ageing' as const,
            title: 'Umur permintaan terbuka',
            description: 'Permintaan yang dibuka atau ditahan, yang paling lama di atas.',
            columns: ['Permintaan', 'Hari dibuka', 'Lamaran berjalan'],
            rows: report.opening_ages.map((one) => [`${one.number} · ${one.title}`, one.days_open, one.running]),
            empty: 'Tidak ada permintaan yang terbuka.',
        },
        {
            section: 'offers' as const,
            title: 'Offer',
            description: 'Versi terakhir yang dikirim pada periode ini, per lamaran.',
            columns: ['Jawaban', 'Jumlah'],
            rows: offers.sent
                ? [
                      ['Dikirim', offers.sent],
                      ['Diterima', offers.accepted],
                      ['Ditolak', offers.declined],
                      ['Kedaluwarsa', offers.expired],
                      ['Tidak dijawab', offers.no_response],
                      ['Ditarik', offers.withdrawn],
                      ['Menunggu jawaban', offers.waiting],
                  ]
                : [],
            empty: 'Belum ada offer yang dikirim pada periode ini.',
        },
        {
            section: 'onboarding' as const,
            title: 'Tugas onboarding terbuka',
            description: 'Semua tugas yang belum selesai sekarang, menurut kelompoknya.',
            columns: ['Kelompok', 'Terbuka', 'Terlambat'],
            rows: report.late_tasks.map((one) => [taskGroupLabels[one.group], one.open, one.late]),
            empty: 'Tidak ada tugas yang terbuka.',
        },
        {
            section: 'onboarding' as const,
            title: 'Kesiapan hari pertama',
            description: `${report.first_day.ready} dari ${report.first_day.hires} karyawan baru tanpa tugas tertunda pada hari pertamanya.`,
            columns: ['Hal', 'Selesai', 'Belum', 'Terlambat', 'Tanpa tugas'],
            rows: report.first_day.hires
                ? report.first_day.items.map((one) => [
                      taskKindLabels[one.kind],
                      one.done,
                      one.open,
                      one.late,
                      one.missing,
                  ])
                : [],
            empty: 'Belum ada karyawan baru yang mulai pada atau setelah awal periode.',
        },
    ];
});

const guide = computed(() => ({
    id: 'ats-reports',
    tour: [
        { target: 'periode', title: 'Periode', text: 'Pilih rentang tanggal yang dihitung.' },
        {
            target: 'corong',
            title: 'Corong tahap',
            text: 'Berapa lamaran pernah sampai di tiap tahap, dan berapa yang berakhir di sana.',
        },
        { target: 'biaya', title: 'Biaya', text: 'Catat biaya tiap sumber kandidat.' },
    ],
    steps: [
        'Pilih periode, lalu tekan Tampilkan. Bawaannya dua belas bulan terakhir.',
        'Tombol CSV mengunduh tabel untuk periode yang tampil. Setiap unduhan tercatat, dan berkasnya tanpa nama orang.',
        ...(props.report
            ? ['Penerimaan offer dihitung dari offer yang sudah dijawab atau kedaluwarsa.']
            : ['Laporan lengkap hanya untuk pengelola rekrutmen.']),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Laporan rekrutmen"
        description="Angka rekrutmen dan onboarding, tanpa data pribadi."
    />

    <Card class="mb-4" data-tour="periode">
        <CardContent>
            <form novalidate class="grid items-end gap-3 sm:grid-cols-[1fr_1fr_auto]" @submit.prevent="show">
                <FormField id="rp-from" v-slot="field" label="Dari tanggal">
                    <DatePicker id="rp-from" v-model="period.from" :aria-describedby="field.describedby" />
                </FormField>
                <FormField id="rp-to" v-slot="field" label="Sampai tanggal">
                    <DatePicker id="rp-to" v-model="period.to" :aria-describedby="field.describedby" />
                </FormField>
                <Button type="submit">Tampilkan</Button>
            </form>
        </CardContent>
    </Card>

    <dl class="mb-4 grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <Card v-for="one in tiles" :key="one.label" class="gap-1">
            <CardContent>
                <dt class="text-sm text-muted-foreground">{{ one.label }}</dt>
                <dd class="text-2xl font-semibold tabular-nums">{{ one.value }}</dd>
            </CardContent>
        </Card>
    </dl>

    <div class="grid items-start gap-4 xl:grid-cols-2">
        <div data-tour="corong">
            <ReportTable
                title="Corong dan drop-off"
                description="Lamaran yang masuk pada periode ini, menurut tahap yang pernah dilalui."
                :columns="['Tahap', 'Sampai', 'Ditolak', 'Mundur', 'Drop-off']"
                :rows="funnelRows"
                empty="Belum ada lamaran pada periode ini."
                :file="file('funnel')"
            />
        </div>
        <SourceCostsCard :tenant="tenant" :today="today" :costs="costs" />
        <ReportTable
            v-for="one in sections"
            :key="one.title"
            :class="one.section === 'sources' ? 'xl:col-span-2' : ''"
            :title="one.title"
            :description="one.description"
            :columns="one.columns"
            :rows="one.rows"
            :empty="one.empty"
            :file="file(one.section)"
        />
    </div>
</template>
