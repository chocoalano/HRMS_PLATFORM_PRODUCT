<script setup lang="ts">
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Label } from '@/shared/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { performanceRoutes } from '../../api/performance';
import { useReviewForm } from '../../composables/useReviews';
import { anonymous, percent, planStatusLabels, relationLabels } from '../../schemas/performance';
import type { Answers, Cycle, CycleCompetency, ReviewedGoals, ReviewTask } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    cycle: Cycle;
    review: ReviewTask;
    open: boolean;
    competencies: CycleCompetency[];
    answers: Answers | null;
    goals: ReviewedGoals | null;
    self_assessment: Answers | null;
}>();

const filling = useReviewForm(props.tenant, props.review.id, props.competencies, props.answers);
const { form, sending, error } = filling;

const nameless = computed(() => anonymous(props.review.relation));
const scale = computed(() => props.cycle.settings.scale_labels);
const self = (competency: number) => props.self_assessment?.ratings.find((one) => one.competency_id === competency);
const kept = (competency: number) => props.answers?.ratings.find((one) => one.competency_id === competency);
const point = (score: number | null | undefined) =>
    score ? `${score} · ${scale.value[score - 1] ?? ''}` : 'Tidak diberi nilai';

const guide = {
    id: 'performance-review',
    tour: [
        { target: 'kerahasiaan', title: 'Siapa yang melihat', text: 'Apakah jawaban ini tercatat atas nama Anda.' },
        { target: 'bahan', title: 'Bahan penilaian', text: 'Capaian target dan penilaian diri orang yang Anda nilai.' },
        { target: 'kompetensi', title: 'Kompetensi', text: 'Beri nilai 1 sampai 5 dan komentar bila perlu.' },
        { target: 'kirim', title: 'Simpan atau kirim', text: 'Draf bisa diubah; yang terkirim tidak.' },
    ],
    steps: [
        'Beri nilai pada setiap kompetensi.',
        'Simpan draf bila belum selesai.',
        'Kirim bila sudah yakin. Sesudah dikirim tidak bisa diubah.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="`Menilai ${review.name}`"
        :description="`${cycle.name} · sebagai ${relationLabels[review.relation].toLowerCase()}`"
        :back="{ href: performanceRoutes.reviewsCycle(cycle.id), label: 'Penilaian saya' }"
    />

    <div class="flex min-w-0 flex-col gap-6">
        <div data-tour="kerahasiaan">
            <Notice v-if="nameless" title="Tanpa nama">
                Sesudah dikirim, jawaban disimpan tanpa nama Anda dan tidak bisa dibuka lagi, termasuk oleh Anda. HR
                baru melihat hasil gabungan setelah penilaian ditutup, dan hanya bila cukup banyak yang menjawab. Selama
                masih draf, jawaban tersimpan atas nama Anda. Hindari menulis hal yang menunjukkan siapa Anda.
            </Notice>
            <Notice v-else title="Atas nama Anda">
                Jawaban ini tercatat atas nama Anda dan dapat dibaca
                {{ review.relation === 'self' ? 'HR serta atasan Anda.' : 'HR.' }}
            </Notice>
        </div>

        <Notice v-if="!open && review.submitted" tone="success">
            Sudah dikirim.
            <template v-if="nameless">Jawaban tanpa nama tidak bisa dibuka lagi.</template>
        </Notice>
        <Notice v-else-if="!open" tone="warning">Penilaian sudah ditutup sebelum ini dikirim.</Notice>

        <Card v-if="goals" data-tour="bahan">
            <CardHeader class="flex flex-row flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Capaian target</h2>
                <span class="flex items-center gap-2 text-sm">
                    <Badge variant="outline">{{ planStatusLabels[goals.status] }}</Badge>
                    {{ percent(goals.progress) }}
                </span>
            </CardHeader>
            <CardContent class="flex flex-col gap-2">
                <p v-if="goals.status !== 'approved'" class="text-sm text-muted-foreground">
                    Target ini belum disetujui, jadi tidak ikut dalam skor.
                </p>
                <p v-if="!goals.goals.length" class="text-sm text-muted-foreground" role="status">Tidak ada target.</p>
                <ul v-else class="divide-y">
                    <li v-for="goal in goals.goals" :key="goal.id" class="flex flex-wrap justify-between gap-2 py-2">
                        <span class="min-w-0 break-words">{{ goal.title }}</span>
                        <span class="text-sm text-muted-foreground">
                            bobot {{ goal.weight }} · {{ percent(goal.achievement) }}
                        </span>
                    </li>
                </ul>
                <p v-if="self_assessment?.summary" class="text-sm break-words whitespace-pre-line">
                    <span class="font-medium">Catatan diri:</span> {{ self_assessment.summary }}
                </p>
            </CardContent>
        </Card>

        <form class="flex min-w-0 flex-col gap-4" @submit.prevent="filling.ask">
            <div data-tour="kompetensi" class="flex min-w-0 flex-col gap-4">
                <Card v-for="(one, place) in competencies" :key="one.competency_id">
                    <CardHeader class="flex flex-col gap-1">
                        <h2 :id="`kompetensi-${one.competency_id}`" class="text-base font-medium break-words">
                            {{ one.name }}
                        </h2>
                        <p v-if="one.description" class="text-sm break-words text-muted-foreground">
                            {{ one.description }}
                        </p>
                        <p v-if="self(one.competency_id)" class="text-sm break-words">
                            <span class="font-medium">Penilaian diri:</span>
                            {{ point(self(one.competency_id)?.score) }}
                            <template v-if="self(one.competency_id)?.comment">
                                - {{ self(one.competency_id)?.comment }}
                            </template>
                        </p>
                    </CardHeader>
                    <CardContent class="flex flex-col gap-3">
                        <template v-if="open">
                            <RadioGroup
                                v-model="form.ratings[place].score"
                                :aria-labelledby="`kompetensi-${one.competency_id}`"
                            >
                                <div v-for="(label, index) in scale" :key="index" class="flex items-start gap-3">
                                    <RadioGroupItem
                                        :id="`nilai-${one.competency_id}-${index}`"
                                        :value="String(index + 1)"
                                        class="mt-0.5"
                                    />
                                    <Label
                                        :for="`nilai-${one.competency_id}-${index}`"
                                        class="flex min-w-0 flex-col items-start gap-0.5 font-normal"
                                    >
                                        <span class="font-medium">{{ index + 1 }} · {{ label }}</span>
                                        <span v-if="one.levels[index]" class="break-words text-muted-foreground">
                                            {{ one.levels[index] }}
                                        </span>
                                    </Label>
                                </div>
                            </RadioGroup>
                            <Label :for="`komentar-${one.competency_id}`">Komentar (opsional)</Label>
                            <Textarea
                                :id="`komentar-${one.competency_id}`"
                                v-model="form.ratings[place].comment"
                                maxlength="1000"
                            />
                        </template>
                        <template v-else-if="kept(one.competency_id)">
                            <p class="text-sm">{{ point(kept(one.competency_id)?.score) }}</p>
                            <p v-if="kept(one.competency_id)?.comment" class="text-sm break-words whitespace-pre-line">
                                {{ kept(one.competency_id)?.comment }}
                            </p>
                        </template>
                    </CardContent>
                </Card>
                <p v-if="!competencies.length" class="text-sm text-muted-foreground" role="status">
                    Tidak ada kompetensi yang dinilai pada siklus ini.
                </p>
            </div>

            <div v-if="open" class="flex flex-col gap-2">
                <Label for="catatan">Catatan keseluruhan{{ competencies.length ? ' (opsional)' : '' }}</Label>
                <Textarea id="catatan" v-model="form.summary" maxlength="1000" />
            </div>
            <p v-else-if="answers?.summary" class="text-sm break-words whitespace-pre-line">
                <span class="font-medium">Catatan keseluruhan:</span> {{ answers.summary }}
            </p>

            <Notice v-if="error" tone="danger">{{ error }}</Notice>

            <div v-if="open" data-tour="kirim" class="flex flex-wrap justify-end gap-2">
                <Button type="button" variant="outline" :disabled="form.processing" @click="filling.save">
                    <Spinner v-if="form.processing && !sending" />
                    Simpan draf
                </Button>
                <Button type="submit" :disabled="form.processing">Kirim penilaian</Button>
            </div>
        </form>
    </div>

    <ConfirmDialog
        v-model:open="sending"
        title="Kirim penilaian?"
        :description="
            nameless
                ? 'Sesudah dikirim, penilaian tidak bisa diubah atau dibuka lagi.'
                : 'Sesudah dikirim, penilaian tidak bisa diubah.'
        "
        confirm-label="Kirim"
        :processing="form.processing"
        @confirm="filling.send"
    />
</template>
