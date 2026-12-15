<script setup lang="ts">
import RetentionCard from '@/shared/components/feedback/RetentionCard.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { attendanceRoutes } from '../../api/routes';
import HolidaysPanel from '../../components/HolidaysPanel.vue';
import MachinesPanel from '../../components/MachinesPanel.vue';
import ShiftsPanel from '../../components/ShiftsPanel.vue';
import SitesPanel from '../../components/SitesPanel.vue';
import type { Assignment, BranchChoice, Holiday, Machine, MachinePin, PersonChoice, Shift, Site } from '../../types';

defineProps<{
    tenant: string;
    sites: Site[];
    people: PersonChoice[];
    assignments: Assignment[];
    branches: BranchChoice[];
    shifts: Shift[];
    week_days: number;
    holidays: Holiday[];
    machines: Machine[];
    machine_pins: MachinePin[];
    retention: { years: number | null };
}>();

const guide = {
    id: 'pengaturan-absensi',
    tour: [
        {
            target: 'tab',
            title: 'Bagian pengaturan',
            text: 'Tab Lokasi mengatur titik absen dan penugasan. Tab Shift mengatur jam kerja. Tab Hari libur mengatur kalender kerja. Tab Mesin menghubungkan mesin absensi. Tab Retensi mengatur berapa lama absen disimpan.',
        },
        {
            target: 'lokasi',
            title: 'Lokasi absensi',
            text: 'Titik, radius, dan zona waktu tempat karyawan boleh absen.',
        },
        { target: 'penugasan', title: 'Penugasan lokasi', text: 'Tanpa penugasan, karyawan belum bisa absen.' },
    ],
    steps: [
        'Tambahkan lokasi: isi koordinat (atau pakai posisi Anda saat berada di sana), radius, dan zona waktunya.',
        'Tugaskan karyawan ke lokasi. Tanpa penugasan, mereka tidak bisa absen.',
        'Aktifkan mode fleksibel untuk pekerja lapangan agar radius tidak membatasi.',
        'Buat pola shift di tab Shift, lalu susun jadwalnya di halaman Roster.',
        'Catat hari libur resmi dan pola hari kerja di tab Hari libur. Cuti dan lembur dihitung dari sini.',
        'Punya mesin absensi? Isi PIN karyawan di tab Mesin, lalu unggah log mesin atau sambungkan adapternya.',
        'Absen lama disimpan selamanya sampai Anda memilih batasnya di tab Retensi. Foto selfie dan bukti koreksi selalu dihapus setelah 90 hari.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Pengaturan absensi"
        description="Lokasi tempat absen, siapa yang boleh absen di sana, pola jam kerja, dan hari libur."
    />

    <Tabs default-value="sites" class="gap-4">
        <TabsList data-tour="tab" class="h-auto! max-w-full flex-wrap justify-start">
            <TabsTrigger value="sites">Lokasi</TabsTrigger>
            <TabsTrigger value="shifts">Shift</TabsTrigger>
            <TabsTrigger value="holidays">Hari libur</TabsTrigger>
            <TabsTrigger value="machines">Mesin</TabsTrigger>
            <TabsTrigger value="retention">Retensi</TabsTrigger>
        </TabsList>
        <TabsContent value="sites">
            <SitesPanel
                :tenant="tenant"
                :sites="sites"
                :people="people"
                :assignments="assignments"
                :branches="branches"
            />
        </TabsContent>
        <TabsContent value="shifts">
            <ShiftsPanel :tenant="tenant" :shifts="shifts" />
        </TabsContent>
        <TabsContent value="holidays">
            <HolidaysPanel :tenant="tenant" :week-days="week_days" :holidays="holidays" />
        </TabsContent>
        <TabsContent value="machines">
            <MachinesPanel :tenant="tenant" :sites="sites" :people="people" :machines="machines" :pins="machine_pins" />
        </TabsContent>
        <TabsContent value="retention">
            <RetentionCard
                class="max-w-2xl"
                :tenant="tenant"
                :action="attendanceRoutes.retention"
                :years="retention.years"
                :minimum="2"
                since="dicatat"
                title="Retensi data absen lama"
                description="Menghapus ketukan absen lama. Laporan untuk masa itu tidak bisa dihitung lagi; data gaji dan audit tetap."
            />
        </TabsContent>
    </Tabs>
</template>
