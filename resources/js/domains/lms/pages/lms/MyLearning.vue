<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { BookOpenIcon } from '@lucide/vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Progress } from '@/shared/components/ui/progress';
import { formatDate } from '@/shared/lib/format';
import { lmsRoutes } from '../../api/lms';
import { formatDuration, percent, quizSummary, standingLabels } from '../../schemas/lms';
import type { LearningRow, Standing } from '../../types/lms';

defineProps<{ courses: LearningRow[]; linked: boolean }>();

const actions: Record<Standing, string> = {
    not_started: 'Mulai belajar',
    in_progress: 'Lanjutkan',
    overdue: 'Lanjutkan',
    done: 'Buka lagi',
};

const guide = {
    id: 'lms-mine',
    tour: [
        {
            target: 'daftar',
            title: 'Kursus Anda',
            text: 'Yang belum selesai di atas, diurutkan dari tenggat terdekat.',
        },
    ],
    steps: [
        'Buka kursus, lalu ikuti materinya satu per satu.',
        'Tekan Tandai selesai di tiap materi. Kursus selesai bila semua materi sudah ditandai.',
        'Waktu belajar dihitung selama halaman materi terbuka dan Anda aktif.',
        'Kursus berkuis selesai setelah kuisnya lulus. Sertifikat bisa diunduh dari kartunya.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Pembelajaran saya" description="Kursus yang ditugaskan kepada Anda." />

    <div data-tour="daftar">
        <Empty v-if="!courses.length">
            <EmptyHeader>
                <EmptyMedia variant="icon"><BookOpenIcon /></EmptyMedia>
                <EmptyTitle>{{ linked ? 'Belum ada kursus' : 'Belum terhubung ke data karyawan' }}</EmptyTitle>
                <EmptyDescription>
                    {{
                        linked
                            ? 'Kursus yang ditugaskan kepada Anda muncul di sini.'
                            : 'Minta HR menghubungkan akun Anda ke data karyawan.'
                    }}
                </EmptyDescription>
            </EmptyHeader>
        </Empty>
        <ul v-else class="grid grid-cols-1 gap-4 md:grid-cols-2">
            <li v-for="course in courses" :key="course.id">
                <Card class="h-full">
                    <CardHeader class="flex flex-col gap-2">
                        <CardTitle class="break-words">{{ course.title }}</CardTitle>
                        <div class="flex flex-wrap gap-1">
                            <Badge v-if="course.mandatory" variant="secondary">Wajib</Badge>
                            <Badge v-if="course.renewal" variant="secondary">Sertifikasi ulang</Badge>
                            <Badge :variant="course.status === 'overdue' ? 'destructive' : 'outline'">
                                {{ standingLabels[course.status] }}
                            </Badge>
                        </div>
                    </CardHeader>
                    <CardContent class="flex flex-1 flex-col gap-3">
                        <p v-if="course.description" class="line-clamp-3 text-sm break-words text-muted-foreground">
                            {{ course.description }}
                        </p>
                        <Progress
                            :model-value="percent(course.done, course.total)"
                            :aria-label="`Kemajuan ${course.title}`"
                        />
                        <p class="text-sm text-muted-foreground">
                            {{ course.done }}/{{ course.total }} materi · waktu belajar
                            {{ formatDuration(course.seconds) }}
                            <template v-if="course.completed_on">
                                · selesai {{ formatDate(course.completed_on) }}
                            </template>
                            <template v-else-if="course.due_on"> · tenggat {{ formatDate(course.due_on) }}</template>
                        </p>
                        <p v-if="course.quiz" class="text-sm text-muted-foreground">{{ quizSummary(course.quiz) }}</p>
                        <div class="mt-auto flex flex-wrap gap-2">
                            <Button as-child>
                                <Link :href="lmsRoutes.learning(course.id)">{{ actions[course.status] }}</Link>
                            </Button>
                            <Button v-if="course.certificate_id" as-child variant="outline">
                                <a
                                    :href="lmsRoutes.certificateFile(course.certificate_id)"
                                    download
                                    :aria-label="`Unduh sertifikat ${course.title}`"
                                >
                                    Sertifikat
                                </a>
                            </Button>
                        </div>
                    </CardContent>
                </Card>
            </li>
        </ul>
    </div>
</template>
