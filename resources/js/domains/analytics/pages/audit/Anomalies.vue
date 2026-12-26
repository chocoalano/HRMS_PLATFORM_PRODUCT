<script setup lang="ts">
import { router, usePage } from '@inertiajs/vue3';
import { ShieldAlertIcon } from '@lucide/vue';
import { computed, ref, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Tabs, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { analyticsRoutes } from '../../api/routes';
import FindingCard from '../../components/FindingCard.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import { statusFilterLabels } from '../../schemas/labels';
import type { AuditCan, Finding, RuleText } from '../../types';

const props = defineProps<{
    tenant: string;
    can: AuditCan;
    /** The status the list is narrowed to; empty for all. */
    status: string;
    rules: RuleText[];
    /** Not there until the server has read it. */
    findings?: Finding[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('audit.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const shown = ref(props.status || 'all');

watch(shown, (value) => {
    router.get(analyticsRoutes.anomalies, value === 'all' ? {} : { status: value }, {
        preserveScroll: true,
        preserveState: true,
    });
});

const guide = computed(() => ({
    id: 'anomali-akses',
    tour: [
        {
            target: 'status',
            title: 'Status temuan',
            text: 'Pisahkan temuan yang masih terbuka dari yang sudah diakui atau diabaikan.',
        },
        {
            target: 'temuan',
            title: 'Temuan',
            text: 'Siapa, aturan apa, kapan, dan berapa banyak. Tautan nama membuka jejak audit orang itu pada hari kejadian.',
        },
        {
            target: 'aturan',
            title: 'Aturan yang dipantau',
            text: 'Tujuh aturan tetap yang dipindai tiap 15 menit. Tidak ada skor tersembunyi.',
        },
    ],
    steps: [
        'Buka temuan yang Terbuka, lalu cek jejak audit pelakunya lewat tautan pada namanya.',
        ...(props.can.manage
            ? [
                  'Isi catatan penanganan, lalu pilih Akui bila benar-benar terjadi dan sudah ditangani, atau Abaikan bila wajar.',
              ]
            : ['Halaman ini hanya dibaca. Mengakui atau mengabaikan temuan memerlukan izin mengelola audit.']),
        'Temuan hanya peringatan: aplikasi tidak memblokir akun dan tidak menghapus apa pun.',
    ],
}));
</script>

<template>
    <PageHeader
        title="Anomali akses"
        description="Pola akses dan ekspor yang tidak biasa, ditemukan oleh aturan tetap."
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin membaca temuan akses di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.finding" tone="danger">{{ problems.finding }}</Notice>
        <Notice v-if="problems.note" tone="danger">{{ problems.note }}</Notice>

        <div data-tour="status">
            <Tabs v-model="shown">
                <TabsList>
                    <TabsTrigger value="all">{{ statusFilterLabels[''] }}</TabsTrigger>
                    <TabsTrigger value="open">{{ statusFilterLabels.open }}</TabsTrigger>
                    <TabsTrigger value="acknowledged">{{ statusFilterLabels.acknowledged }}</TabsTrigger>
                    <TabsTrigger value="dismissed">{{ statusFilterLabels.dismissed }}</TabsTrigger>
                </TabsList>
            </Tabs>
        </div>

        <div data-tour="temuan" class="flex flex-col gap-4">
            <LoadingRows v-if="findings === undefined" label="Memuat temuan" />
            <Empty v-else-if="findings.length === 0">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ShieldAlertIcon /></EmptyMedia>
                    <EmptyTitle>Tidak ada temuan</EmptyTitle>
                    <EmptyDescription>
                        Pemindaian berjalan setiap 15 menit. Temuan baru muncul di sini, dan yang berat tingkatnya
                        dikabarkan lewat bel.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <FindingCard v-for="found in findings ?? []" :key="found.id" :finding="found" :tenant="tenant" :can="can" />
        </div>

        <Card data-tour="aturan">
            <CardHeader>
                <CardTitle class="text-base">Aturan yang dipantau</CardTitle>
                <CardDescription>
                    Aturan ini tertulis dan bisa dijelaskan kepada auditor. Pemindaian tidak memblokir akun dan tidak
                    memakai skor yang tersembunyi.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <ul class="flex flex-col gap-2 text-sm">
                    <li v-for="rule in rules" :key="rule.value">
                        <span class="font-medium">{{ rule.label }}</span>
                        <span class="block text-muted-foreground">{{ rule.text }}</span>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
