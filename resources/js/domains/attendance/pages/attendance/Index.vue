<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { computed, onMounted, onUnmounted, ref } from 'vue';

import { employeeRoutes } from '@/domains/employees';
import StartingActions from '@/shared/components/feedback/StartingActions.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDate } from '@/shared/lib/format';
import { attendanceRoutes } from '../../api/routes';
import ClockCard from '../../components/ClockCard.vue';
import CorrectionDialog from '../../components/CorrectionDialog.vue';
import CorrectionList from '../../components/CorrectionList.vue';
import KeptPunches from '../../components/KeptPunches.vue';
import SessionList from '../../components/SessionList.vue';
import { deviceStore, type KeptPunch } from '../../composables/punchStore';
import { sendKeptPunch } from '../../composables/sendKeptPunch';
import { useKeptPunches } from '../../composables/useKeptPunches';
import { useOfflinePage } from '../../composables/useOfflinePage';
import type { Correction, Place, Session, ShiftChoice } from '../../types';

const props = defineProps<{
    tenant: string;
    linked: boolean;
    places: Place[];
    date: string;
    next: 'in' | 'out';
    today: Session[];
    history: Session[];
    upcoming: Session[];
    corrections: Correction[];
    shifts: ShiftChoice[];
}>();

const page = usePage();
const { can } = useWorkspace();
const email = computed(() => page.props.auth.user?.email ?? 'akun Anda');

const owner = `${props.tenant}:${page.props.auth.user?.email ?? ''}`;
const kept = useKeptPunches(owner, deviceStore, sendKeptPunch);
const { waiting, sending, after } = kept;
const online = ref(true);
const keep = (punch: Omit<KeptPunch, 'owner'>) => kept.keep({ ...punch, owner });

function connection() {
    online.value = navigator.onLine;
    if (online.value) {
        void kept.flush();
    }
}

onMounted(async () => {
    useOfflinePage();
    window.addEventListener('online', connection);
    window.addEventListener('offline', connection);
    await kept.load();
    connection();
});
onUnmounted(() => {
    window.removeEventListener('online', connection);
    window.removeEventListener('offline', connection);
});

const addSelf = computed(() =>
    can('employees.create') ? { label: 'Tambah data saya', href: employeeRoutes.create } : null,
);
const setUp = computed(() =>
    can('attendance.manage') && !page.props.auth.restricted
        ? { label: 'Pengaturan absensi', href: attendanceRoutes.setup }
        : null,
);

const guide = {
    id: 'absensi-saya',
    tour: [
        {
            target: 'tautkan',
            title: 'Belum bisa absen',
            text: 'Akun perlu tertaut ke data karyawan dulu. Tombol ini membawa Anda ke langkahnya.',
        },
        {
            target: 'absen',
            title: 'Absen masuk dan pulang',
            text: 'Buka kamera, ambil selfie, lalu tekan tombol absen. Izinkan lokasi saat browser memintanya.',
        },
        {
            target: 'koreksi',
            title: 'Ajukan koreksi',
            text: 'Lupa atau salah absen? Ajukan di sini, paling lama 31 hari ke belakang.',
        },
        { target: 'hari-ini', title: 'Hari ini', text: 'Jadwal dan jam yang sudah tercatat hari ini.' },
        { target: 'riwayat', title: 'Riwayat', text: 'Catatan 14 hari terakhir.' },
    ],
    steps: [
        'Izinkan lokasi dan kamera saat browser memintanya.',
        'Buka kamera, ambil foto selfie, lalu tekan tombol absen. Jam yang dicatat adalah jam server.',
        'Di luar radius lokasi, isi alasan lalu kirim lagi. Absen itu ditinjau atasan atau HR.',
        'Lupa atau salah absen? Ajukan koreksi (paling lama 31 hari ke belakang).',
        'Tanpa sambungan, absen disimpan di perangkat dan dikirim sendiri saat tersambung (paling lama 72 jam), lalu ditinjau.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Absensi saya" :description="`Hari ini ${formatDate(date)}.`">
        <template v-if="linked" #actions>
            <div data-tour="koreksi"><CorrectionDialog :tenant="tenant" :date="date" :shifts="shifts" /></div>
        </template>
    </PageHeader>

    <div v-if="!linked" class="flex flex-col gap-3">
        <Notice tone="warning">
            Akun Anda belum terhubung ke data karyawan yang aktif, jadi belum bisa absen.
            <template v-if="addSelf">Tambahkan data Anda dengan email {{ email }}; akun tertaut sendiri.</template>
            <template v-else>Minta HR menambahkan atau menautkan data karyawan untuk {{ email }}.</template>
        </Notice>
        <StartingActions data-tour="tautkan" :action="addSelf" />
    </div>
    <div v-else class="grid items-start gap-6 xl:grid-cols-2">
        <div class="flex flex-col gap-6">
            <div v-if="!places.length" class="flex flex-col gap-3">
                <Notice tone="warning">
                    Anda belum ditugaskan ke lokasi absensi mana pun.
                    {{ setUp ? 'Tugaskan diri Anda sebelum absen.' : 'Minta HR menugaskan Anda sebelum absen.' }}
                </Notice>
                <StartingActions :action="setUp" />
            </div>
            <ClockCard data-tour="absen" v-else :tenant="tenant" :next="after ?? next" :places="places" :keep="keep" />
            <Notice v-if="!online" tone="warning">
                Tidak ada sambungan. Absen disimpan di perangkat ini dan dikirim saat tersambung.
            </Notice>
            <KeptPunches
                v-if="waiting.length"
                :waiting="waiting"
                :sending="sending"
                @send="kept.flush"
                @discard="kept.discard"
            />
            <Card data-tour="hari-ini">
                <CardHeader>
                    <h2 class="text-base font-medium">Hari ini</h2>
                </CardHeader>
                <CardContent>
                    <SessionList :sessions="today" empty="Tidak ada jadwal dan belum ada absen hari ini." />
                </CardContent>
            </Card>
        </div>
        <div class="flex flex-col gap-6">
            <Card v-if="corrections.length">
                <CardHeader>
                    <h2 class="text-base font-medium">Pengajuan koreksi</h2>
                </CardHeader>
                <CardContent>
                    <CorrectionList :tenant="tenant" :corrections="corrections" />
                </CardContent>
            </Card>
            <Card>
                <CardHeader>
                    <h2 class="text-base font-medium">Jadwal 7 hari ke depan</h2>
                </CardHeader>
                <CardContent>
                    <SessionList :sessions="upcoming" empty="Belum ada jadwal." />
                </CardContent>
            </Card>
            <Card data-tour="riwayat">
                <CardHeader>
                    <h2 class="text-base font-medium">Riwayat 14 hari</h2>
                </CardHeader>
                <CardContent>
                    <SessionList :sessions="history" empty="Belum ada riwayat." />
                </CardContent>
            </Card>
        </div>
    </div>
</template>
