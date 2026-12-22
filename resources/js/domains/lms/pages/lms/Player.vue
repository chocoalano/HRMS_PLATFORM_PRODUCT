<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import { CheckCircle2Icon, CircleIcon } from '@lucide/vue';
import { computed, ref, useTemplateRef, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { lmsRoutes } from '../../api/lms';
import LessonContent from '../../components/LessonContent.vue';
import { useHeartbeat } from '../../composables/useHeartbeat';
import { formatDuration, kindLabels, quizSummary } from '../../schemas/lms';
import type { Player } from '../../types/lms';

const props = defineProps<{ tenant: string; enrollment: Player; beat_every: number }>();

const content = useTemplateRef<InstanceType<typeof LessonContent>>('content');
const lesson = computed(() => props.enrollment.lesson);
const beatUrl = () => (lesson.value ? lmsRoutes.heartbeat(props.enrollment.id, lesson.value.id) : null);

const seconds = ref(lesson.value?.seconds ?? 0);
/** Set once the server has noted the lesson as opened, which finishing it needs. */
const opened = ref(false);
watch(
    () => lesson.value?.id,
    () => {
        seconds.value = lesson.value?.seconds ?? 0;
        opened.value = false;
    },
);

useHeartbeat({
    url: beatUrl,
    tenant: props.tenant,
    every: props.beat_every,
    playing: () => content.value?.playing() ?? false,
    onSeconds: (url, total) => {
        if (url !== beatUrl()) return;
        seconds.value = total;
        opened.value = true;
    },
});

const flat = computed(() => props.enrollment.chapters.flatMap((chapter) => chapter.lessons));
const next = computed(() => {
    const at = flat.value.findIndex((one) => one.id === lesson.value?.id);

    return at >= 0 ? (flat.value[at + 1] ?? null) : null;
});
const doneCount = computed(() => flat.value.filter((one) => one.done).length);

const page = usePage();
const refusal = computed(() => (page.props.errors as Record<string, string> | undefined)?.lesson);

const finishing = ref(false);
function finish() {
    if (!lesson.value) return;
    router.post(
        lmsRoutes.completion(props.enrollment.id, lesson.value.id),
        { tenant: props.tenant },
        {
            preserveScroll: true,
            onStart: () => (finishing.value = true),
            onFinish: () => (finishing.value = false),
        },
    );
}

const guide = {
    id: 'lms-player',
    tour: [
        { target: 'materi', title: 'Materi', text: 'Tonton, baca, atau buka materinya di sini.' },
        { target: 'selesai', title: 'Tandai selesai', text: 'Tandai tiap materi yang sudah Anda pelajari.' },
        { target: 'daftar', title: 'Daftar materi', text: 'Pindah ke materi lain kapan saja.' },
        { target: 'kuis', title: 'Kuis', text: 'Terbuka sesudah semua materi ditandai selesai.' },
    ],
    steps: [
        'Pelajari materi yang terbuka, lalu tekan Tandai selesai.',
        'Lanjut ke materi berikutnya. Kursus selesai bila semua materi sudah ditandai.',
        'Bila kursusnya berkuis, kerjakan kuisnya sesudah semua materi; kursus selesai setelah lulus.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="enrollment.title"
        :description="enrollment.description || undefined"
        :back="{ href: lmsRoutes.mine, label: 'Pembelajaran saya' }"
    />

    <Notice v-if="enrollment.completed_on" tone="success" class="mb-4">
        Anda menyelesaikan kursus ini pada {{ formatDate(enrollment.completed_on) }}.
        <Link :href="lmsRoutes.certificates" class="underline">Lihat sertifikat</Link>
    </Notice>
    <p v-else-if="enrollment.due_on" class="mb-4 text-sm text-muted-foreground">
        Selesaikan paling lambat {{ formatDate(enrollment.due_on) }}.
    </p>

    <Card v-if="enrollment.quiz" data-tour="kuis" class="mb-4">
        <CardContent class="flex flex-wrap items-center justify-between gap-3">
            <p class="min-w-0 text-sm break-words">
                {{
                    doneCount < flat.length && !enrollment.quiz.passed
                        ? 'Kuis terbuka sesudah semua materi ditandai selesai.'
                        : quizSummary(enrollment.quiz)
                }}
            </p>
            <Button as-child :variant="doneCount < flat.length ? 'outline' : 'default'">
                <Link :href="lmsRoutes.quiz(enrollment.id)">
                    {{ enrollment.quiz.passed || enrollment.quiz.exhausted ? 'Lihat hasil kuis' : 'Buka kuis' }}
                </Link>
            </Button>
        </CardContent>
    </Card>

    <div class="grid grid-cols-1 items-start gap-4 lg:grid-cols-[minmax(0,1fr)_20rem]">
        <Card v-if="lesson" data-tour="materi" class="min-w-0">
            <CardHeader class="flex flex-col gap-2">
                <CardTitle class="break-words">{{ lesson.title }}</CardTitle>
                <div class="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                    <Badge variant="outline">{{ kindLabels[lesson.kind] }}</Badge>
                    <span role="status">Waktu belajar: {{ formatDuration(seconds) }}</span>
                </div>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <LessonContent ref="content" :lesson="lesson" />
                <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
                <div data-tour="selesai" class="flex flex-wrap items-center gap-2 border-t pt-4">
                    <Badge v-if="lesson.done" variant="secondary">
                        <CheckCircle2Icon aria-hidden="true" />
                        Sudah selesai
                    </Badge>
                    <Button v-else :disabled="finishing || !opened" :aria-busy="finishing" @click="finish">
                        <Spinner v-if="finishing" />
                        Tandai selesai
                    </Button>
                    <Button v-if="next" as-child variant="outline">
                        <Link :href="lmsRoutes.learningLesson(enrollment.id, next.id)">Materi berikutnya</Link>
                    </Button>
                </div>
            </CardContent>
        </Card>
        <p v-else class="text-sm text-muted-foreground">Kursus ini tidak berisi materi.</p>

        <Card data-tour="daftar">
            <CardHeader>
                <CardTitle>Daftar materi ({{ doneCount }}/{{ flat.length }})</CardTitle>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <nav aria-label="Daftar materi" class="flex flex-col gap-4">
                    <div v-for="(chapter, at) in enrollment.chapters" :key="chapter.id" class="flex flex-col gap-1">
                        <p class="text-sm font-medium break-words">{{ at + 1 }}. {{ chapter.title }}</p>
                        <ul class="flex flex-col">
                            <li v-for="one in chapter.lessons" :key="one.id">
                                <Link
                                    :href="lmsRoutes.learningLesson(enrollment.id, one.id)"
                                    :aria-current="one.id === lesson?.id ? 'page' : undefined"
                                    class="flex items-start gap-2 rounded-md px-2 py-2 text-sm outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50 aria-[current=page]:bg-muted aria-[current=page]:font-medium"
                                >
                                    <CheckCircle2Icon
                                        v-if="one.done"
                                        aria-label="Selesai"
                                        class="mt-0.5 size-4 shrink-0 text-emerald-600 dark:text-emerald-500"
                                    />
                                    <CircleIcon
                                        v-else
                                        aria-label="Belum selesai"
                                        class="mt-0.5 size-4 shrink-0 text-muted-foreground"
                                    />
                                    <span class="min-w-0 break-words">{{ one.title }}</span>
                                </Link>
                            </li>
                        </ul>
                    </div>
                </nav>
            </CardContent>
        </Card>
    </div>
</template>
