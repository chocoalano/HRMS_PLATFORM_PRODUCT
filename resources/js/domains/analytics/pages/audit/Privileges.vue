<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { formatDateTime } from '@/shared/lib/format';
import { permissionLabels } from '@/shared/lib/labels';
import type { Permission } from '@/shared/types';
import LoadingRows from '../../components/LoadingRows.vue';
import { routeText } from '../../schemas/audit';
import type { PrivilegeReport } from '../../types';

defineProps<{
    tenant: string;
    /** Not there until the server has read it. */
    report?: PrivilegeReport;
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('audit.view'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);

const known = (name: string): name is Permission => Object.hasOwn(permissionLabels, name);
const described = (name: string) => (known(name) ? permissionLabels[name] : name);

const guide = computed(() => ({
    id: 'hak-akses',
    tour: [
        {
            target: 'izin',
            title: 'Izin yang sensitif',
            text: 'Tiap izin yang membuka data orang atau mengubah akses, dengan siapa yang memegangnya.',
        },
        {
            target: 'jalur',
            title: 'Cara memegangnya',
            text: 'Hibah langsung diberikan atas nama orang itu; peran memberi izin kepada semua pemegangnya.',
        },
    ],
    steps: [
        'Periksa siapa yang memegang tiap izin, dan cabut yang tidak lagi perlu lewat halaman Izin.',
        'Hibah langsung ditandai khusus karena tidak terlihat dari peran orang itu.',
        'Tanggal pemberian berasal dari jejak audit; yang diberikan sebelum pencatatan dimulai tidak punya tanggal.',
    ],
}));
</script>

<template>
    <PageHeader
        title="Hak akses"
        description="Siapa memegang izin yang sensitif, lewat peran atau hibah langsung."
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin membaca hak akses di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.report" tone="danger">{{ problems.report }}</Notice>
        <LoadingRows v-if="report === undefined" label="Memuat hak akses" :rows="4" />
        <div v-else class="flex flex-col gap-4" data-tour="izin">
            <p class="text-sm text-muted-foreground">Per {{ formatDateTime(report.as_of) }}.</p>
            <Card v-for="line in report.lines" :key="line.permission">
                <CardHeader>
                    <CardTitle class="font-mono text-base">{{ line.permission }}</CardTitle>
                    <CardDescription>{{ described(line.permission) }}</CardDescription>
                </CardHeader>
                <CardContent>
                    <p v-if="line.holders.length === 0" class="text-sm text-muted-foreground">
                        Belum ada yang memegang izin ini.
                    </p>
                    <ul v-else class="flex flex-col gap-3" data-tour="jalur">
                        <li v-for="holder in line.holders" :key="holder.name" class="flex flex-col gap-1">
                            <span class="font-medium">{{ holder.name }}</span>
                            <span
                                v-for="(route, at) in holder.routes"
                                :key="at"
                                class="flex flex-wrap items-center gap-2 text-sm text-muted-foreground"
                            >
                                <Badge :variant="route.kind === 'direct' ? 'destructive' : 'outline'">{{
                                    routeText(route)
                                }}</Badge>
                                <template v-if="route.since">sejak {{ formatDateTime(route.since) }}</template>
                                <template v-else>tanggal pemberian tidak tercatat</template>
                            </span>
                        </li>
                    </ul>
                </CardContent>
            </Card>
        </div>
    </div>
</template>
