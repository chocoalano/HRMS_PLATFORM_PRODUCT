<script setup lang="ts">
import RetentionCard from '@/shared/components/feedback/RetentionCard.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { attendanceRoutes } from '../../api/routes';
import CompanyNetworksCard from '../../components/CompanyNetworksCard.vue';
import FacesPanel from '../../components/FacesPanel.vue';
import HolidaysPanel from '../../components/HolidaysPanel.vue';
import KiosksPanel from '../../components/KiosksPanel.vue';
import MachinesPanel from '../../components/MachinesPanel.vue';
import ShiftsPanel from '../../components/ShiftsPanel.vue';
import SitesPanel from '../../components/SitesPanel.vue';
import type {
    Assignment,
    BranchChoice,
    EnrolledFace,
    Holiday,
    Kiosk,
    LogProfile,
    Machine,
    MachinePin,
    PersonChoice,
    Shift,
    Site,
} from '../../types';

defineProps<{
    tenant: string;
    sites: Site[];
    company_networks: string;
    your_ip: string;
    people: PersonChoice[];
    assignments: Assignment[];
    branches: BranchChoice[];
    shifts: Shift[];
    week_days: number;
    holidays: Holiday[];
    machines: Machine[];
    machine_pins: MachinePin[];
    kiosks: Kiosk[];
    faces: EnrolledFace[];
    face_provider: string;
    log_profiles: LogProfile[];
    retention: { years: number | null };
}>();

const guide = {
    id: 'pengaturan-absensi',
    tour: [
        {
            target: 'tab',
            title: 'Bagian pengaturan',
            text: 'Tab Lokasi mengatur titik absen dan penugasan. Tab Jaringan mengatur IP perusahaan. Tab Shift mengatur jam kerja. Tab Hari libur mengatur kalender kerja. Tab Mesin menghubungkan mesin absensi. Tab Kiosk mengatur tablet absen bersama dan wajah acuan. Tab Retensi mengatur berapa lama absen disimpan.',
        },
        {
            target: 'lokasi',
            title: 'Lokasi absensi',
            text: 'Titik, radius, dan zona waktu tempat karyawan boleh absen.',
        },
        { target: 'penugasan', title: 'Penugasan lokasi', text: 'Tanpa penugasan, karyawan belum bisa absen.' },
        {
            target: 'jaringan',
            title: 'Jaringan perusahaan',
            text: 'Alamat IP publik yang diterima di semua lokasi. Wi-Fi dan aturannya diisi per lokasi.',
        },
        {
            target: 'kiosk',
            title: 'Kiosk absensi',
            text: 'Daftarkan tablet bersama di satu lokasi. Tokennya hanya tampil sekali setelah kiosk dibuat.',
        },
        {
            target: 'wajah',
            title: 'Wajah acuan',
            text: 'Wajah yang dipakai kiosk untuk mencocokkan foto saat absen. Wajib dengan persetujuan karyawan.',
        },
    ],
    steps: [
        'Tambahkan lokasi: isi koordinat (atau pakai posisi Anda saat berada di sana), radius, dan zona waktunya.',
        'Tugaskan karyawan ke lokasi. Tanpa penugasan, mereka tidak bisa absen.',
        'Aktifkan mode fleksibel untuk pekerja lapangan agar radius dan jaringan tidak membatasi.',
        'Ingin absen hanya dari jaringan kantor? Isi alamat IP publik kantor di tab Jaringan atau di lokasinya, dan Wi-Fi kantor di lokasinya. Pilih apakah absen di luar jaringan ditinjau dulu atau ditolak.',
        'Wi-Fi hanya dibaca aplikasi di ponsel. Di iPhone, pembacaan Wi-Fi memerlukan izin khusus dari Apple, jadi alamat IP lebih andal.',
        'Ingin absen di tablet bersama? Daftarkan kiosk di tab Kiosk, salin tokennya ke program kiosk, dan isi PIN karyawan di tab Mesin. Karyawan juga bisa menunjukkan kode QR dari aplikasi di ponselnya.',
        'Kiosk yang diatur "Cocokkan dengan wajah terdaftar" membutuhkan wajah acuan karyawan dan persetujuannya. Wajah yang tidak cocok, foto layar, atau karyawan tanpa wajah acuan tetap tercatat, tetapi menunggu tinjauan di Persetujuan absensi.',
        'Buat pola shift di tab Shift, lalu susun jadwalnya di halaman Roster.',
        'Catat hari libur resmi dan pola hari kerja di tab Hari libur. Cuti dan lembur dihitung dari sini.',
        'Punya mesin absensi? Isi PIN karyawan di tab Mesin, lalu unggah log mesin, daftarkan nomor serinya (ADMS), atau pakai program penghubung.',
        'PIN mesin yang belum dikenal muncul di daftar mesin. Isi PIN-nya, lalu tekan Tarik ulang log.',
        'Kolom ekspor mesin Anda berbeda? Pilih "Petakan kolom sendiri", tekan Baca kolom, lalu simpan sebagai profil.',
        'Ketukan mesin yang berpasangan masuk dan pulang langsung tercatat. Yang hanya sebelah menunggu tinjauan.',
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
            <TabsTrigger value="networks">Jaringan</TabsTrigger>
            <TabsTrigger value="shifts">Shift</TabsTrigger>
            <TabsTrigger value="holidays">Hari libur</TabsTrigger>
            <TabsTrigger value="machines">Mesin</TabsTrigger>
            <TabsTrigger value="kiosks">Kiosk</TabsTrigger>
            <TabsTrigger value="retention">Retensi</TabsTrigger>
        </TabsList>
        <TabsContent value="sites">
            <SitesPanel
                :tenant="tenant"
                :sites="sites"
                :people="people"
                :assignments="assignments"
                :branches="branches"
                :your-ip="your_ip"
            />
        </TabsContent>
        <TabsContent value="networks">
            <CompanyNetworksCard :tenant="tenant" :saved="company_networks" :your-ip="your_ip" />
        </TabsContent>
        <TabsContent value="shifts">
            <ShiftsPanel :tenant="tenant" :shifts="shifts" />
        </TabsContent>
        <TabsContent value="holidays">
            <HolidaysPanel :tenant="tenant" :week-days="week_days" :holidays="holidays" />
        </TabsContent>
        <TabsContent value="machines">
            <MachinesPanel
                :tenant="tenant"
                :sites="sites"
                :people="people"
                :machines="machines"
                :pins="machine_pins"
                :profiles="log_profiles"
            />
        </TabsContent>
        <TabsContent value="kiosks">
            <div class="flex max-w-3xl flex-col gap-6">
                <KiosksPanel :tenant="tenant" :sites="sites" :kiosks="kiosks" :face-provider="face_provider" />
                <FacesPanel :tenant="tenant" :people="people" :faces="faces" :face-provider="face_provider" />
            </div>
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
