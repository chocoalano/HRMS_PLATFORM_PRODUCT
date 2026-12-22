<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { AwardIcon, SearchIcon } from '@lucide/vue';
import { ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { lmsRoutes } from '../../api/lms';
import CertificateLine from '../../components/CertificateLine.vue';
import type { CertificateRow } from '../../types/lms';

const props = defineProps<{
    certificates: CertificateRow[];
    searches: boolean;
    serial: string | null;
    found: CertificateRow | null;
}>();

const typed = ref(props.serial ?? '');
const search = () =>
    router.get(lmsRoutes.certificates, typed.value.trim() ? { serial: typed.value.trim() } : {}, {
        preserveState: true,
    });

const guide = {
    id: 'lms-certificates',
    tour: [{ target: 'daftar', title: 'Sertifikat Anda', text: 'Unduh sertifikat sebagai PDF.' }],
    steps: [
        'Sertifikat terbit sendiri saat kursus bersertifikat selesai.',
        'Unduh PDF-nya, atau cocokkan nomor serinya.',
        'Bila ada masa berlaku, kursus ditugaskan lagi sebelum habis.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Sertifikat" description="Sertifikat dari kursus yang Anda selesaikan." />

    <Card v-if="searches" class="mb-4">
        <CardHeader>
            <CardTitle>Periksa nomor seri</CardTitle>
            <CardDescription>Untuk mencocokkan sertifikat yang ditunjukkan seseorang.</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-3">
            <form novalidate class="flex flex-wrap gap-2" @submit.prevent="search">
                <Input
                    v-model="typed"
                    class="w-full sm:w-72"
                    maxlength="24"
                    aria-label="Nomor seri"
                    placeholder="XXXX-XXXX-XXXX-XXXX"
                />
                <Button type="submit" variant="outline">
                    <SearchIcon aria-hidden="true" />
                    Cari
                </Button>
            </form>
            <Notice v-if="serial && !found" tone="warning">Tidak ada sertifikat dengan nomor {{ serial }}.</Notice>
            <CertificateLine v-if="found" :certificate="found" named />
        </CardContent>
    </Card>

    <div data-tour="daftar">
        <Empty v-if="!certificates.length">
            <EmptyHeader>
                <EmptyMedia variant="icon"><AwardIcon /></EmptyMedia>
                <EmptyTitle>Belum ada sertifikat</EmptyTitle>
                <EmptyDescription>Selesaikan kursus bersertifikat untuk mendapatkannya.</EmptyDescription>
            </EmptyHeader>
        </Empty>
        <ul v-else class="grid grid-cols-1 gap-4 md:grid-cols-2">
            <li v-for="one in certificates" :key="one.id">
                <Card class="h-full">
                    <CardContent>
                        <CertificateLine :certificate="one" />
                    </CardContent>
                </Card>
            </li>
        </ul>
    </div>
</template>
