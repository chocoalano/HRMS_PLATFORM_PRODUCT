<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { leaveRoutes } from '../../api/routes';
import LeaveBookPanel from '../../components/LeaveBookPanel.vue';
import LeaveCollectivePanel from '../../components/LeaveCollectivePanel.vue';
import LeaveGrantsPanel from '../../components/LeaveGrantsPanel.vue';
import LeaveReportPanel from '../../components/LeaveReportPanel.vue';
import LeaveTypesPanel from '../../components/LeaveTypesPanel.vue';
import type { BookRequest, CollectiveDay, LeavePerson, LeaveReport, LeaveType } from '../../types';

defineProps<{
    tenant: string;
    types: LeaveType[];
    people: LeavePerson[];
    requests: BookRequest[];
    collective_days: CollectiveDay[];
    report: LeaveReport;
}>();

const page = usePage();
/** Kinds of leave and collective days concern the whole company. */
const limited = computed(() => page.props.auth.restricted === true);

const guide = {
    id: 'kelola-cuti',
    tour: [
        {
            target: 'tab',
            title: 'Bagian halaman',
            text: 'Jenis cuti dan syaratnya, jatah dan saldo karyawan, cuti bersama, daftar pengajuan, lalu laporan.',
        },
    ],
    steps: [
        'Buat jenis cuti, atau pakai aturan dasar lalu periksa sesuai peraturan perusahaan.',
        'Beri jatah ke karyawan untuk jenis yang memakai saldo, misalnya cuti tahunan. Atau atur jenisnya supaya jatah datang otomatis.',
        'Tetapkan cuti bersama di tabnya sendiri, lalu pilih siapa yang tetap masuk.',
        'Cuti yang sudah disetujui bisa dibatalkan di tab Pengajuan; saldonya kembali.',
        'Tab Laporan merangkum saldo, cuti hangus, cuti terpakai per jenis, dan berapa lama pengajuan menunggu.',
        'Hari libur dan pola hari kerja diatur di Pengaturan absensi.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :back="{ href: leaveRoutes.mine, label: 'Cuti saya' }"
        title="Kelola cuti"
        :description="
            limited
                ? 'Jatah, saldo, dan pengajuan karyawan cabang Anda.'
                : 'Jenis cuti, jatah, saldo, dan pengajuan seluruh karyawan.'
        "
    />

    <Tabs :default-value="limited ? 'grants' : 'types'" class="gap-4">
        <TabsList data-tour="tab" class="h-auto! max-w-full flex-wrap justify-start">
            <TabsTrigger v-if="!limited" value="types">Jenis cuti</TabsTrigger>
            <TabsTrigger value="grants">Jatah dan saldo</TabsTrigger>
            <TabsTrigger v-if="!limited" value="collective">Cuti bersama</TabsTrigger>
            <TabsTrigger value="requests">Pengajuan</TabsTrigger>
            <TabsTrigger value="report">Laporan</TabsTrigger>
        </TabsList>
        <TabsContent v-if="!limited" value="types">
            <LeaveTypesPanel :tenant="tenant" :types="types" />
        </TabsContent>
        <TabsContent value="grants">
            <LeaveGrantsPanel :tenant="tenant" :types="types" :people="people" />
        </TabsContent>
        <TabsContent v-if="!limited" value="collective">
            <LeaveCollectivePanel :tenant="tenant" :days="collective_days" :types="types" :people="people" />
        </TabsContent>
        <TabsContent value="requests">
            <LeaveBookPanel :tenant="tenant" :requests="requests" />
        </TabsContent>
        <TabsContent value="report">
            <LeaveReportPanel :report="report" />
        </TabsContent>
    </Tabs>
</template>
