<script setup lang="ts">
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import SwapList from '../../components/SwapList.vue';
import SwapRequestForm from '../../components/SwapRequestForm.vue';
import type { ShiftOffer, Swap } from '../../types';

defineProps<{ tenant: string; can_ask: boolean; mine: ShiftOffer[]; theirs: ShiftOffer[]; swaps: Swap[] }>();

const guide = {
    id: 'tukar-shift',
    tour: [
        {
            target: 'ajukan',
            title: 'Ajukan tukar',
            text: 'Pilih satu shift Anda dan satu shift rekan yang belum dimulai, lalu isi alasannya.',
        },
        {
            target: 'daftar',
            title: 'Status permintaan',
            text: 'Ajakan dari rekan dijawab di sini. Permintaan Anda bisa dibatalkan selama belum diputuskan.',
        },
    ],
    steps: [
        'Pilih shift Anda dan shift rekan satu departemen, maksimal 31 hari ke depan.',
        'Rekan menyetujui dulu, lalu atasan Anda atau HR yang memutuskan.',
        'Jadwal baru berubah setelah disetujui. Sebelum itu, masuk sesuai jadwal Anda sekarang.',
        'Shift yang sudah dimulai, sudah ada absennya, atau membuat jadwal bentrok tidak bisa ditukar.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Tukar shift" description="Bertukar jadwal dengan rekan satu departemen." />

    <div class="grid items-start gap-6 xl:grid-cols-2">
        <Card data-tour="ajukan">
            <CardHeader>
                <h2 class="text-base font-medium">Ajukan tukar</h2>
            </CardHeader>
            <CardContent>
                <Notice v-if="!can_ask" tone="warning">
                    Tukar shift memerlukan data karyawan yang tertaut dengan akun Anda dan berisi departemen. Minta HR
                    melengkapinya.
                </Notice>
                <Notice v-else-if="!mine.length">Anda belum punya shift mendatang yang bisa ditukar.</Notice>
                <Notice v-else-if="!theirs.length">Belum ada shift rekan satu departemen yang bisa diminta.</Notice>
                <SwapRequestForm v-else :tenant="tenant" :mine="mine" :theirs="theirs" />
            </CardContent>
        </Card>
        <Card data-tour="daftar">
            <CardHeader>
                <h2 class="text-base font-medium">Permintaan saya</h2>
            </CardHeader>
            <CardContent>
                <SwapList :tenant="tenant" :swaps="swaps" />
            </CardContent>
        </Card>
    </div>
</template>
