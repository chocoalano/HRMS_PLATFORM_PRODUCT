<script setup lang="ts">
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import CutoffPanel from '../../components/CutoffPanel.vue';
import SalaryPanel from '../../components/SalaryPanel.vue';
import SimulationPanel from '../../components/SimulationPanel.vue';
import type { PayRow, SalaryLine } from '../../types';

defineProps<{
    tenant: string;
    month: string;
    from: string;
    to: string;
    cutoff_day: number | null;
    warnings: string[];
    rows: PayRow[];
    salaries: SalaryLine[];
}>();

const guide = {
    id: 'payroll',
    tour: [
        {
            target: 'tab',
            title: 'Tiga bagian',
            text: 'Hasil simulasi, gaji yang dipakai menghitungnya, dan tanggal cut-off periode.',
        },
        {
            target: 'bulan',
            title: 'Pilih periode',
            text: 'Angka dihitung ulang dari data terbaru setiap kali halaman dibuka.',
        },
        {
            target: 'peringatan',
            title: 'Yang belum beres',
            text: 'Pengajuan yang belum diputuskan atau gaji yang belum diisi. Selesaikan dulu.',
        },
        {
            target: 'rincian',
            title: 'Rincian',
            text: 'Upah per hari kerja, dikurangi cuti tanpa upah, ditambah lembur yang disetujui.',
        },
    ],
    steps: [
        'Isi gaji tiap karyawan di tab Gaji karyawan.',
        'Atur tanggal cut-off bila periode gaji bukan bulan kalender.',
        'Pilih bulan, selesaikan peringatan yang muncul, lalu periksa rinciannya.',
        'Unduh CSV untuk diperiksa atau diolah di aplikasi penggajian. Hasil ini belum termasuk PPh 21 dan BPJS.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Simulasi payroll"
        description="Perkiraan upah satu periode dari gaji, cuti, dan lembur. Tidak ada yang dibayar dari sini."
    />

    <Tabs default-value="simulation" class="gap-4">
        <TabsList data-tour="tab">
            <TabsTrigger value="simulation">Simulasi</TabsTrigger>
            <TabsTrigger value="salaries">Gaji karyawan</TabsTrigger>
            <TabsTrigger value="cutoff">Cut-off</TabsTrigger>
        </TabsList>
        <TabsContent value="simulation">
            <SimulationPanel :month="month" :from="from" :to="to" :warnings="warnings" :rows="rows" />
        </TabsContent>
        <TabsContent value="salaries">
            <SalaryPanel :tenant="tenant" :salaries="salaries" />
        </TabsContent>
        <TabsContent value="cutoff">
            <CutoffPanel :tenant="tenant" :cutoff-day="cutoff_day" />
        </TabsContent>
    </Tabs>
</template>
