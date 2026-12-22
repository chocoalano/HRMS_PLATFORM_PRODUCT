<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { ClipboardCheckIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate } from '@/shared/lib/format';
import { performanceRoutes } from '../../api/performance';
import OutcomeDetail from '../../components/OutcomeDetail.vue';
import { useAcknowledgement } from '../../composables/useResults';
import { groupLabels, number, score } from '../../schemas/performance';
import type { Cycle, CycleOption, MyResult } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    has_record: boolean;
    cycles: CycleOption[];
    cycle: Cycle | null;
    result: MyResult | null;
}>();

const choices = computed(() => props.cycles.map((one) => ({ value: String(one.id), label: one.name })));
const choose = (cycle: string) => router.get(performanceRoutes.myResultCycle(Number(cycle)));
const acknowledging = computed(() => useAcknowledgement(props.tenant, props.cycle?.id ?? 0));
const scale = computed(() => {
    const labels = props.cycle?.settings.scale_labels ?? [];
    const value = props.result?.final_score;

    return value ? labels[Math.round(Number(value)) - 1] : undefined;
});

const guide = {
    id: 'performance-my-result',
    tour: [
        { target: 'ringkasan', title: 'Skor akhir', text: 'Hasil Anda pada siklus yang sudah terbit.' },
        { target: 'rincian', title: 'Rincian', text: 'Nilai dan komentar per kompetensi.' },
        { target: 'pengakuan', title: 'Pengakuan', text: 'Nyatakan sudah membaca, dengan tanggapan bila perlu.' },
    ],
    steps: [
        'Hasil muncul sesudah HR menerbitkan siklusnya.',
        'Kelompok penilai yang terlalu sedikit digabung atau tidak ditampilkan.',
        'Baca, lalu tekan Saya sudah membaca. Pengakuan hanya sekali.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Hasil saya" description="Hasil kinerja Anda yang sudah diterbitkan." />

    <div class="flex min-w-0 flex-col gap-6">
        <Notice v-if="!has_record" tone="warning">Akun Anda belum terhubung ke data karyawan. Hubungi HR.</Notice>

        <Empty v-if="!cycle || !result" data-tour="ringkasan">
            <EmptyHeader>
                <EmptyMedia variant="icon"><ClipboardCheckIcon /></EmptyMedia>
                <EmptyTitle>Belum ada hasil yang terbit</EmptyTitle>
                <EmptyDescription>Anda diberi tahu lewat lonceng begitu hasil siklus diterbitkan.</EmptyDescription>
            </EmptyHeader>
        </Empty>

        <template v-else>
            <div class="flex flex-wrap items-center gap-3">
                <OptionSelect
                    v-if="cycles.length > 1"
                    :model-value="String(cycle.id)"
                    :options="choices"
                    class="w-full sm:w-72"
                    aria-label="Pilih siklus"
                    @update:model-value="choose"
                />
                <span v-else class="font-medium break-words">{{ cycle.name }}</span>
            </div>

            <Card data-tour="ringkasan">
                <CardHeader class="flex flex-col gap-1">
                    <h2 class="text-base font-medium">Skor akhir</h2>
                    <p class="text-3xl font-semibold tabular-nums">{{ score(result.final_score) }}</p>
                    <p v-if="scale" class="text-sm">{{ scale }}</p>
                    <p class="text-sm text-muted-foreground">
                        Target {{ score(result.kpi) }} ({{ cycle.settings.kpi_weight }}%) · kompetensi
                        {{ score(result.competency) }} ({{ cycle.settings.competency_weight }}%)
                    </p>
                    <p v-if="result.calibrated" class="text-sm text-muted-foreground">
                        Skor akhir sudah disesuaikan dalam kalibrasi komite.
                    </p>
                    <p v-if="result.published_on" class="text-sm text-muted-foreground">
                        Terbit {{ formatDate(result.published_on) }}
                    </p>
                </CardHeader>
            </Card>

            <Card data-tour="rincian">
                <CardHeader class="flex flex-col gap-1">
                    <h2 class="text-base font-medium">Rincian kompetensi</h2>
                    <p v-if="result.groups.length" class="text-sm text-muted-foreground">
                        {{
                            result.groups
                                .map(
                                    (one) =>
                                        `${groupLabels[one.group]}: ${one.score ? number(one.score) : '-'} (${one.responses} jawaban)`,
                                )
                                .join(' · ')
                        }}
                    </p>
                    <p v-else class="text-sm text-muted-foreground">Belum ada jawaban yang bisa ditampilkan.</p>
                </CardHeader>
                <CardContent class="flex flex-col gap-4">
                    <OutcomeDetail :competencies="result.competencies" :summaries="result.summaries" />
                </CardContent>
            </Card>

            <Card data-tour="pengakuan">
                <CardHeader><h2 class="text-base font-medium">Pengakuan</h2></CardHeader>
                <CardContent class="flex flex-col gap-3">
                    <template v-if="result.acknowledged_on">
                        <p class="text-sm">
                            Anda mengakui sudah membaca pada {{ formatDate(result.acknowledged_on) }}.
                        </p>
                        <p v-if="result.response" class="text-sm break-words text-muted-foreground">
                            Tanggapan Anda: {{ result.response }}
                        </p>
                    </template>
                    <form v-else class="flex flex-col gap-3" @submit.prevent="acknowledging.asking.value = true">
                        <div class="flex flex-col gap-1">
                            <Label for="result-response">Tanggapan (opsional)</Label>
                            <Textarea
                                id="result-response"
                                v-model="acknowledging.form.response_text"
                                maxlength="1000"
                                :aria-invalid="!!acknowledging.error.value || undefined"
                            />
                            <p class="text-sm text-muted-foreground">Dibaca HR.</p>
                        </div>
                        <p v-if="acknowledging.error.value" class="text-sm text-destructive" role="alert">
                            {{ acknowledging.error.value }}
                        </p>
                        <Button type="submit" class="w-fit" :disabled="acknowledging.form.processing">
                            <Spinner v-if="acknowledging.form.processing" />
                            Saya sudah membaca
                        </Button>
                    </form>
                </CardContent>
            </Card>

            <ConfirmDialog
                v-model:open="acknowledging.asking.value"
                title="Akui hasil ini?"
                description="Pengakuan dan tanggapan hanya bisa dikirim sekali."
                confirm-label="Saya sudah membaca"
                :processing="acknowledging.form.processing"
                @confirm="acknowledging.send"
            />
        </template>
    </div>
</template>
