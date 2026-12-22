<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { ListChecksIcon, SettingsIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Toolbar from '@/shared/components/layout/Toolbar.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { formatDate } from '@/shared/lib/format';
import { onboardingRoutes } from '../../api/onboarding';
import { readinessLabels, readinessVariant } from '../../schemas/onboarding';
import type { ReadyRow } from '../../types/onboarding';

const props = defineProps<{
    tenant: string;
    rows: ReadyRow[];
    today: string;
}>();

const things = [
    { key: 'email', label: 'Email' },
    { key: 'laptop', label: 'Laptop' },
    { key: 'access_card', label: 'Kartu akses' },
    { key: 'documents', label: 'Dokumen' },
    { key: 'orientation', label: 'Orientasi' },
] as const;

const unfinished = (row: ReadyRow) => !row.left && row.done < row.total;

const filter = ref('open');
const query = ref('');
const filters = computed(() => [
    { value: 'open', label: 'Berjalan', count: props.rows.filter(unfinished).length },
    { value: 'late', label: 'Ada yang terlambat', count: props.rows.filter((row) => row.late && !row.left).length },
    { value: 'all', label: 'Semua', count: props.rows.length },
]);
const shown = computed(() => {
    const sought = query.value.trim().toLowerCase();

    return props.rows.filter(
        (row) =>
            (filter.value === 'all' || (filter.value === 'open' ? unfinished(row) : row.late > 0 && !row.left)) &&
            (!sought || `${row.name} ${row.number} ${row.department ?? ''}`.toLowerCase().includes(sought)),
    );
});

const guide = {
    id: 'ats-onboarding',
    tour: [
        { target: 'templat', title: 'Templat', text: 'Daftar tugas per departemen diatur di sini.' },
        { target: 'saring', title: 'Saring', text: 'Lihat yang masih berjalan, yang terlambat, atau semuanya.' },
        {
            target: 'daftar',
            title: 'Kesiapan hari pertama',
            text: 'Email, laptop, kartu akses, dokumen, dan orientasi tiap karyawan baru. Buka untuk melihat tugasnya.',
        },
    ],
    steps: [
        'Karyawan baru muncul di sini setelah lamarannya dijadikan karyawan.',
        'Buka namanya untuk memberi penanggung jawab, menyelesaikan tugas, mengaktifkan, atau mengundang masuk.',
        'Pemilik tugas diingatkan sehari sebelum tenggat; yang terlambat diteruskan ke HR.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Onboarding"
        description="Kesiapan karyawan baru menjelang dan sesudah hari pertama."
    >
        <template #actions>
            <Button as-child variant="outline" data-tour="templat">
                <Link :href="onboardingRoutes.templates">
                    <SettingsIcon aria-hidden="true" />
                    Templat tugas
                </Link>
            </Button>
        </template>
    </PageHeader>

    <div data-tour="saring" class="mb-4">
        <Toolbar
            :filters="filters"
            :filter="filter"
            :query="query"
            placeholder="Cari nama, nomor, atau departemen"
            @update:filter="filter = String($event)"
            @update:query="query = String($event)"
        />
    </div>

    <Card data-tour="daftar">
        <CardContent>
            <Empty v-if="!rows.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ListChecksIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada karyawan baru</EmptyTitle>
                    <EmptyDescription>
                        Jadikan kandidat di tahap Hired sebagai karyawan dari halaman lamarannya.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <p v-else-if="!shown.length" class="py-6 text-center text-sm text-muted-foreground" role="status">
                Tidak ada yang cocok dengan saringan ini.
            </p>
            <ul v-else class="divide-y">
                <li v-for="row in shown" :key="row.conversion_id" class="py-3 first:pt-0 last:pb-0">
                    <Link
                        :href="onboardingRoutes.employee(row.conversion_id)"
                        class="flex flex-col gap-2 rounded-md p-1 outline-none hover:bg-muted/50 focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        <span class="flex flex-wrap items-center justify-between gap-2">
                            <span class="min-w-0 font-medium break-words">{{ row.name }}</span>
                            <span class="flex flex-wrap items-center gap-2">
                                <Badge v-if="row.left" variant="outline">Sudah keluar</Badge>
                                <Badge v-else-if="row.waiting" variant="secondary">Belum mulai</Badge>
                                <Badge v-if="row.late && !row.left" variant="destructive">
                                    {{ row.late }} terlambat
                                </Badge>
                                <Badge variant="outline">{{ row.done }} dari {{ row.total }} selesai</Badge>
                            </span>
                        </span>
                        <span class="text-sm break-words text-muted-foreground">
                            {{ row.number }}
                            <template v-if="row.position"> · {{ row.position }}</template>
                            <template v-if="row.department"> · {{ row.department }}</template>
                            · mulai {{ formatDate(row.start_date) }}
                        </span>
                        <span class="flex flex-wrap gap-2">
                            <Badge v-for="thing in things" :key="thing.key" :variant="readinessVariant(row[thing.key])">
                                {{ thing.label }}: {{ readinessLabels[row[thing.key]] }}
                            </Badge>
                        </span>
                    </Link>
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
