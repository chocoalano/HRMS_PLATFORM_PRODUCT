<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { PlusIcon, TargetIcon } from '@lucide/vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { formatDate } from '@/shared/lib/format';
import { performanceRoutes } from '../../api/performance';
import CycleDialog from '../../components/CycleDialog.vue';
import { useCycleForm } from '../../composables/useCycles';
import { cycleStatusLabels, scopeLabels } from '../../schemas/performance';
import type { Cycle, CycleSettings } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    cycles: Cycle[];
    departments: string[];
    branches: string[];
    defaults: CycleSettings;
}>();

const editor = useCycleForm(props.tenant, () => props.defaults);

const guide = {
    id: 'performance-cycles',
    tour: [
        { target: 'baru', title: 'Siklus baru', text: 'Tentukan periode, peserta, dan bobot penilaian.' },
        {
            target: 'daftar',
            title: 'Siklus yang ada',
            text: 'Buka sebuah siklus untuk mengurus peserta dan targetnya.',
        },
    ],
    steps: [
        'Buat draf siklus: periode, batas tanggal masuk, cakupan peserta, dan bobot nilai.',
        'Buka siklus, lalu pilih kompetensi dan tulis target perusahaan atau departemen.',
        'Tekan Buka penyusunan target. Sesudah itu pengaturan dikunci dan peserta diberi tahu.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Siklus kinerja" description="Periode penilaian, target, dan peserta.">
        <template #actions>
            <Button data-tour="baru" @click="editor.open()">
                <PlusIcon aria-hidden="true" />
                Siklus baru
            </Button>
        </template>
    </PageHeader>

    <div data-tour="daftar">
        <Empty v-if="!cycles.length">
            <EmptyHeader>
                <EmptyMedia variant="icon"><TargetIcon /></EmptyMedia>
                <EmptyTitle>Belum ada siklus</EmptyTitle>
                <EmptyDescription>Buat siklus pertama untuk mulai menyusun target.</EmptyDescription>
            </EmptyHeader>
        </Empty>
        <Card v-else>
            <CardContent>
                <ul class="divide-y">
                    <li v-for="cycle in cycles" :key="cycle.id" class="py-3 first:pt-0 last:pb-0">
                        <Link
                            :href="performanceRoutes.cycle(cycle.id)"
                            class="flex flex-wrap items-center justify-between gap-2 rounded-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                        >
                            <span class="min-w-0">
                                <span class="block font-medium break-words">{{ cycle.name }}</span>
                                <span class="block text-sm text-muted-foreground">
                                    {{ formatDate(cycle.starts_on) }} - {{ formatDate(cycle.ends_on) }} ·
                                    {{ scopeLabels[cycle.scope_kind] }}
                                </span>
                            </span>
                            <Badge variant="outline">{{ cycleStatusLabels[cycle.status] }}</Badge>
                        </Link>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>

    <CycleDialog :editor="editor" :departments="departments" :branches="branches" />
</template>
