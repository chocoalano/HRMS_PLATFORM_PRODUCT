<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { FilePenLineIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { OptionSelect } from '@/shared/components/ui/select';
import { performanceRoutes } from '../../api/performance';
import { cycleStatusLabels, relationLabels } from '../../schemas/performance';
import type { Cycle, CycleOption, ReviewTask } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    has_record: boolean;
    cycles: CycleOption[];
    cycle: Cycle | null;
    reviews: ReviewTask[];
}>();

const choices = computed(() => props.cycles.map((one) => ({ value: String(one.id), label: one.name })));
const choose = (cycle: string) => router.get(performanceRoutes.reviewsCycle(Number(cycle)));
const open = computed(() => props.cycle?.status === 'review');
const waiting = computed(() => (open.value ? props.reviews.filter((one) => !one.submitted).length : 0));

function state(one: ReviewTask) {
    if (one.submitted) return 'Terkirim';
    if (!open.value) return 'Tidak dikirim';

    return one.started ? 'Draf' : 'Belum diisi';
}

const guide = {
    id: 'performance-my-reviews',
    tour: [
        { target: 'siklus', title: 'Siklus', text: 'Pilih siklus yang mau Anda lihat.' },
        { target: 'daftar', title: 'Penilaian Anda', text: 'Orang yang perlu Anda nilai, termasuk diri sendiri.' },
    ],
    steps: [
        'Buka tiap nama, beri nilai 1 sampai 5 pada setiap kompetensi.',
        'Simpan draf kapan saja. Sesudah dikirim, penilaian tidak bisa diubah.',
        'Kirim semua sebelum HR menutup penilaian.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Penilaian saya" description="Penilaian yang perlu Anda isi." />

    <div class="flex min-w-0 flex-col gap-6">
        <Notice v-if="!has_record" tone="warning"> Akun Anda belum terhubung ke data karyawan. Hubungi HR. </Notice>

        <Empty v-if="!cycle" data-tour="daftar">
            <EmptyHeader>
                <EmptyMedia variant="icon"><FilePenLineIcon /></EmptyMedia>
                <EmptyTitle>Belum ada penilaian untuk Anda</EmptyTitle>
                <EmptyDescription>Muncul setelah HR membuka tahap penilaian sebuah siklus.</EmptyDescription>
            </EmptyHeader>
        </Empty>

        <template v-else>
            <div data-tour="siklus" class="flex flex-wrap items-center gap-3">
                <OptionSelect
                    v-if="cycles.length > 1"
                    :model-value="String(cycle.id)"
                    :options="choices"
                    class="w-full sm:w-72"
                    aria-label="Pilih siklus"
                    @update:model-value="choose"
                />
                <span v-else class="font-medium break-words">{{ cycle.name }}</span>
                <Badge variant="outline">{{ cycleStatusLabels[cycle.status] }}</Badge>
                <span v-if="waiting" class="text-sm text-muted-foreground">{{ waiting }} belum dikirim</span>
            </div>

            <Card data-tour="daftar">
                <CardContent>
                    <ul class="divide-y">
                        <li
                            v-for="one in reviews"
                            :key="one.id"
                            class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0 last:pb-0"
                        >
                            <span class="min-w-0 break-words">
                                <span class="font-medium">{{ one.name }}</span>
                                <span class="block text-sm text-muted-foreground">
                                    Sebagai {{ relationLabels[one.relation].toLowerCase() }}
                                </span>
                            </span>
                            <span class="flex flex-wrap items-center gap-2">
                                <Badge :variant="one.submitted ? 'default' : 'secondary'">{{ state(one) }}</Badge>
                                <Button as-child :variant="open && !one.submitted ? 'default' : 'outline'" size="sm">
                                    <Link
                                        :href="performanceRoutes.review(one.id)"
                                        :aria-label="`${open && !one.submitted ? 'Isi' : 'Lihat'} penilaian ${one.name}`"
                                    >
                                        {{ open && !one.submitted ? 'Isi' : 'Lihat' }}
                                    </Link>
                                </Button>
                            </span>
                        </li>
                    </ul>
                </CardContent>
            </Card>
        </template>
    </div>
</template>
