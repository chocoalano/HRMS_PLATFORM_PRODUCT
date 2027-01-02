<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { ActivityIcon, PlugIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDateTime } from '@/shared/lib/format';
import HealthCard from '../../components/HealthCard.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import { healthLabels, healthTones } from '../../schemas/labels';
import type { Health } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

defineProps<{
    tenant: string;
    /** Not there until the server has worked it out. */
    health?: Health;
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('integrations.manage'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);

const guide = {
    id: 'integrations-health',
    tour: [
        {
            target: 'ringkasan',
            title: 'Ringkasan',
            text: 'Keadaan terburuk di antara sambungan yang dinilai, dan kapan dihitung.',
        },
        {
            target: 'sambungan',
            title: 'Tiap sambungan',
            text: 'Umur antrean, galat dan latensi 24 jam, serta kapan terakhir berhasil.',
        },
    ],
    steps: [
        'Halaman ini dihitung saat dibuka; muat ulang untuk melihat keadaan terbaru.',
        'Belum dikonfigurasi berarti belum ada yang diatur untuk sambungan itu. Itu bukan berarti sehat.',
        'Menurun atau Gagal: buka Antrean gagal untuk melihat butirnya, dan buka insiden bila perlu dilacak.',
        `SSO dikelola platform. ${appName.value} hanya menampilkan jumlah akun yang ditangguhkan dan dihapus yang diketahuinya.`,
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Kesehatan integrasi"
        :description="`Keadaan sambungan ${appName} ke sistem lain: antrean, galat, dan kesegarannya.`"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin mengelola integrasi di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.health" tone="danger">{{ problems.health }}</Notice>

        <LoadingRows v-if="health === undefined" label="Menghitung kesehatan" :rows="4" />
        <Empty v-else-if="health.connections.length === 0">
            <EmptyHeader>
                <EmptyMedia variant="icon"><PlugIcon /></EmptyMedia>
                <EmptyTitle>Belum ada sambungan yang dipantau</EmptyTitle>
                <EmptyDescription>Sambungan muncul di sini begitu ada yang diatur.</EmptyDescription>
            </EmptyHeader>
        </Empty>
        <template v-else>
            <div data-tour="ringkasan" class="flex flex-wrap items-center gap-3 text-sm">
                <ActivityIcon aria-hidden="true" class="size-4 text-muted-foreground" />
                <span>Keadaan terburuk yang dinilai:</span>
                <Badge :variant="healthTones[health.worst]">{{ healthLabels[health.worst] }}</Badge>
                <span class="text-muted-foreground">
                    Dihitung saat halaman dibuka, {{ formatDateTime(health.at) }}.
                </span>
            </div>
            <div data-tour="sambungan" class="grid items-start gap-4 md:grid-cols-2 xl:grid-cols-3">
                <HealthCard v-for="connection in health.connections" :key="connection.key" :connection="connection" />
            </div>
        </template>
    </div>
</template>
