<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Label } from '@/shared/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { lmsRoutes } from '../../api/lms';
import { useQuizSitting } from '../../composables/useQuizSitting';
import { formatClock } from '../../schemas/lms';
import type { Sitting } from '../../types/lms';

const props = defineProps<{ tenant: string; quiz: Sitting }>();

const { chosen, left, sending, starting, unanswered, start, send } = useQuizSitting(props.tenant, () => props.quiz);

const page = usePage();
const refusal = computed(() => (page.props.errors as Record<string, string> | undefined)?.quiz);

const asking = ref(false);
function submit() {
    if (unanswered.value > 0) asking.value = true;
    else send();
}

const limit = computed(() =>
    props.quiz.time_limit_minutes ? `${props.quiz.time_limit_minutes} menit` : 'tanpa batas waktu',
);
const attemptsLeft = computed(() => Math.max(0, props.quiz.standing.allowed - props.quiz.standing.used));

const guide = {
    id: 'lms-quiz',
    tour: [
        { target: 'aturan', title: 'Aturan kuis', text: 'Nilai lulus, jumlah soal, waktu, dan sisa percobaan.' },
        { target: 'kerjakan', title: 'Kerjakan', text: 'Mulai percobaan, pilih jawaban, lalu kirim.' },
    ],
    steps: [
        'Tandai semua materi selesai, lalu tekan Mulai percobaan.',
        'Pilih satu jawaban tiap soal, lalu tekan Kirim jawaban sebelum waktunya habis.',
        'Jawaban benar tidak ditampilkan. Nilai dan hasilnya tampil sesudah dikirim.',
        'Bila percobaan habis dan belum lulus, hubungi L&D.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="`Kuis: ${quiz.title}`"
        :back="{ href: lmsRoutes.learning(quiz.enrollment_id), label: 'Materi kursus' }"
    />

    <Notice v-if="refusal" tone="danger" class="mb-4">{{ refusal }}</Notice>

    <div class="flex min-w-0 flex-col gap-4">
        <Card data-tour="aturan">
            <CardContent>
                <dl class="grid grid-cols-2 gap-3 text-sm sm:grid-cols-4">
                    <div>
                        <dt class="text-muted-foreground">Nilai lulus</dt>
                        <dd class="font-medium">{{ quiz.pass_score }}%</dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Soal</dt>
                        <dd class="font-medium">{{ quiz.questions }} soal</dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Waktu</dt>
                        <dd class="font-medium">{{ limit }}</dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Percobaan tersisa</dt>
                        <dd class="font-medium">{{ attemptsLeft }} dari {{ quiz.standing.allowed }}</dd>
                    </div>
                </dl>
            </CardContent>
        </Card>

        <div data-tour="kerjakan" class="flex min-w-0 flex-col gap-4">
            <form v-if="quiz.running" novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="submit">
                <p
                    v-if="left !== null"
                    role="timer"
                    class="sticky top-2 z-10 self-start rounded-md border bg-background px-3 py-1 font-medium shadow-sm"
                    :class="left <= 60 ? 'text-destructive' : ''"
                >
                    Sisa waktu {{ formatClock(left) }}
                </p>
                <Card v-for="(one, at) in quiz.running.questions" :key="one.item">
                    <CardHeader>
                        <CardTitle
                            :id="`soal-${one.item}`"
                            class="text-base leading-relaxed wrap-break-word whitespace-pre-line"
                        >
                            {{ at + 1 }}. {{ one.question }}
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        <RadioGroup v-model="chosen[one.item]" :aria-labelledby="`soal-${one.item}`" class="gap-3">
                            <div v-for="(option, place) in one.options" :key="place" class="flex items-start gap-3">
                                <RadioGroupItem
                                    :id="`soal-${one.item}-${place}`"
                                    :value="String(place)"
                                    class="mt-0.5"
                                />
                                <Label :for="`soal-${one.item}-${place}`" class="min-w-0 leading-normal font-normal">
                                    <span class="wrap-break-word">{{ option }}</span>
                                </Label>
                            </div>
                        </RadioGroup>
                    </CardContent>
                </Card>
                <div class="flex flex-wrap items-center gap-3">
                    <Button type="submit" :disabled="sending" :aria-busy="sending">
                        <Spinner v-if="sending" />
                        Kirim jawaban
                    </Button>
                    <span class="text-sm text-muted-foreground" role="status">
                        {{ unanswered ? `${unanswered} soal belum dijawab` : 'Semua soal sudah dijawab' }}
                    </span>
                </div>
            </form>
            <Notice v-else-if="quiz.standing.passed || quiz.completed_on" tone="success">
                {{ quiz.standing.passed ? 'Anda lulus kuis ini.' : 'Kursus ini sudah selesai.' }}
                <Link :href="lmsRoutes.certificates" class="underline">Lihat sertifikat</Link>
            </Notice>
            <Notice v-else-if="!quiz.lessons_done" tone="info">
                Kuis terbuka sesudah semua materi ditandai selesai.
                <Link :href="lmsRoutes.learning(quiz.enrollment_id)" class="underline">Kembali ke materi</Link>
            </Notice>
            <Notice v-else-if="quiz.standing.exhausted" tone="warning">
                Percobaan Anda sudah habis. Hubungi L&amp;D bila perlu kesempatan lagi.
            </Notice>
            <div v-else class="flex flex-col items-start gap-2">
                <p v-if="quiz.time_limit_minutes" class="text-sm text-muted-foreground">
                    Waktu berjalan sejak percobaan dimulai, juga bila halaman ditutup.
                </p>
                <Button :disabled="starting" :aria-busy="starting" @click="start">
                    <Spinner v-if="starting" />
                    Mulai percobaan
                </Button>
            </div>
        </div>

        <Card v-if="quiz.past.length">
            <CardHeader>
                <CardTitle>Riwayat percobaan</CardTitle>
            </CardHeader>
            <CardContent>
                <ul class="divide-y">
                    <li
                        v-for="one in quiz.past"
                        :key="one.number"
                        class="flex flex-wrap items-center justify-between gap-2 py-2 text-sm"
                    >
                        <span>
                            Percobaan {{ one.number }} · {{ formatDate(one.on) }} · nilai {{ one.percent }}%
                            <template v-if="one.expired"> · waktu habis</template>
                        </span>
                        <Badge :variant="one.passed ? 'secondary' : 'outline'">
                            {{ one.passed ? 'Lulus' : 'Belum lulus' }}
                        </Badge>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>

    <ConfirmDialog
        :open="asking"
        title="Kirim dengan soal kosong?"
        :description="`${unanswered} soal belum dijawab dan dihitung salah. Percobaan ini tidak bisa diulang.`"
        confirm-label="Kirim jawaban"
        :processing="sending"
        @update:open="(open) => (asking = open)"
        @confirm="
            asking = false;
            send();
        "
    />
</template>
