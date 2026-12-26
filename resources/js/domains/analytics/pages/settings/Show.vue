<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { analyticsRoutes } from '../../api/routes';
import LoadingRows from '../../components/LoadingRows.vue';
import WatchForm from '../../components/WatchForm.vue';
import type { WatchLimits, WatchSettings } from '../../types';

defineProps<{
    tenant: string;
    /** What is kept, or the code's where nothing was set. Not there until the server has read it. */
    settings?: WatchSettings;
    /** The code's own numbers, which are what stands until the organisation sets its own. */
    defaults: WatchSettings;
    limits: WatchLimits;
    /** Something was set. */
    customized: boolean;
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('analytics.manage'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);

const guide = {
    id: 'analytics-settings',
    tour: [
        {
            target: 'lonjakan',
            title: 'Lonjakan akses',
            text: 'Berapa baris akses atau ekspor oleh satu orang, dalam berapa menit, sebelum dianggap tidak biasa.',
        },
        {
            target: 'cakupan',
            title: 'Cakupan dan penolakan',
            text: 'Berapa karyawan berbeda yang dibuka satu orang dalam sehari, dan berapa penolakan beruntun dalam satu jam.',
        },
        {
            target: 'jam',
            title: 'Jam kerja ekspor',
            text: 'Ekspor data sensitif di luar jam ini dan di akhir pekan (bila dicentang) membunyikan bel.',
        },
        {
            target: 'simpan',
            title: 'Simpan',
            text: 'Perubahan berlaku pada pemindaian dan unduhan berikutnya. Pakai nilai bawaan hanya mengisi ulang formulir.',
        },
    ],
    steps: [
        'Selama belum diubah, organisasi memakai nilai bawaan aplikasi; nilai itu tampil di bawah tiap isian.',
        'Makin kecil angka lonjakan, cakupan, dan penolakan, makin banyak temuan di halaman Anomali akses. Tiap angka punya batas dan ditolak bila di luarnya.',
        'Jam kerja ekspor dibaca menurut zona waktu organisasi. Jam mulai harus lebih awal dari jam selesai; 24 berarti sampai tengah malam.',
        'Perubahan tidak menghitung ulang temuan yang sudah ada. Jejak audit mencatat nama pengaturan yang berubah, bukan angkanya.',
        'Pakai nilai bawaan mengisi ulang formulir dengan nilai bawaan; tekan Simpan untuk menerapkannya.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Pemantauan akses"
        description="Ambang temuan akses tidak biasa dan jam kerja ekspor organisasi ini."
        :back="{ href: analyticsRoutes.dashboard, label: 'Ringkasan' }"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin mengelola analytics di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.threshold" tone="danger">{{ problems.threshold }}</Notice>
        <Notice v-if="problems.hours" tone="danger">{{ problems.hours }}</Notice>
        <Notice v-if="!customized && settings" tone="info">
            Memakai nilai bawaan aplikasi. Ubah dan simpan untuk menetapkan angka organisasi ini.
        </Notice>

        <LoadingRows v-if="settings === undefined" label="Memuat pengaturan" :rows="4" />
        <WatchForm
            v-else
            :key="JSON.stringify(settings)"
            :tenant="tenant"
            :settings="settings"
            :defaults="defaults"
            :errors="problems"
        />
    </div>
</template>
