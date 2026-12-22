<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { GraduationCapIcon, PlusIcon } from '@lucide/vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { lmsRoutes } from '../../api/lms';
import CourseDialog from '../../components/CourseDialog.vue';
import { useCourseForm } from '../../composables/useCourseForm';
import type { CourseRow } from '../../types/lms';

const props = defineProps<{ tenant: string; courses: CourseRow[] }>();

const editor = useCourseForm(props.tenant);

const guide = {
    id: 'lms-courses',
    tour: [
        { target: 'baru', title: 'Kursus baru', text: 'Beri judul, lalu isi bab dan materinya.' },
        { target: 'daftar', title: 'Kursus yang ada', text: 'Buka sebuah kursus untuk mengurus materi dan peserta.' },
    ],
    steps: [
        'Buat draf kursus: judul, wajib atau tidak, dan tenggatnya.',
        'Buka kursus, tambahkan bab dan materi: video, PDF, presentasi, tautan, atau tulisan.',
        'Terbitkan. Sesudah itu tugaskan orangnya langsung atau lewat aturan.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Kursus" description="Materi pelatihan, penugasan, dan kemajuan belajar.">
        <template #actions>
            <Button data-tour="baru" @click="editor.open()">
                <PlusIcon aria-hidden="true" />
                Kursus baru
            </Button>
        </template>
    </PageHeader>

    <div data-tour="daftar">
        <Empty v-if="!courses.length">
            <EmptyHeader>
                <EmptyMedia variant="icon"><GraduationCapIcon /></EmptyMedia>
                <EmptyTitle>Belum ada kursus</EmptyTitle>
                <EmptyDescription>Buat kursus pertama untuk mulai menyusun materi.</EmptyDescription>
            </EmptyHeader>
        </Empty>
        <Card v-else>
            <CardContent>
                <ul class="divide-y">
                    <li v-for="course in courses" :key="course.id" class="py-3 first:pt-0 last:pb-0">
                        <Link
                            :href="lmsRoutes.course(course.id)"
                            class="flex flex-wrap items-center justify-between gap-2 rounded-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                        >
                            <span class="min-w-0">
                                <span class="block font-medium break-words">{{ course.title }}</span>
                                <span class="block text-sm text-muted-foreground">
                                    {{ course.enrolled }} peserta · {{ course.completed }} selesai
                                    <template v-if="course.due_days"> · tenggat {{ course.due_days }} hari</template>
                                </span>
                            </span>
                            <span class="flex flex-wrap gap-1">
                                <Badge v-if="course.mandatory" variant="secondary">Wajib</Badge>
                                <Badge v-if="course.archived" variant="outline">Diarsipkan</Badge>
                                <Badge v-if="!course.published" variant="outline">Draf</Badge>
                                <template v-else>
                                    <Badge variant="outline">
                                        Terbit versi {{ course.has_draft ? course.version - 1 : course.version }}
                                    </Badge>
                                    <Badge v-if="course.has_draft" variant="outline">Ada draf</Badge>
                                </template>
                            </span>
                        </Link>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>

    <CourseDialog :editor="editor" />
</template>
