<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { ArchiveIcon, ArchiveRestoreIcon, PlusIcon, SendIcon, UsersIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { formatDate } from '@/shared/lib/format';
import { lmsRoutes } from '../../api/lms';
import AssignmentPanel from '../../components/AssignmentPanel.vue';
import ChapterDialog from '../../components/ChapterDialog.vue';
import DetailsCard from '../../components/DetailsCard.vue';
import EnrolleeList from '../../components/EnrolleeList.vue';
import LessonDialog from '../../components/LessonDialog.vue';
import OutlineList from '../../components/OutlineList.vue';
import QuizPanel from '../../components/QuizPanel.vue';
import { useCourseActions } from '../../composables/useCourseActions';
import { useChapterForm, useLessonForm } from '../../composables/useLessonForms';
import { moveWarning } from '../../schemas/lms';
import type { Chapter, Course, Enrollee, Lesson, Limits, PersonOption, Question, Rule } from '../../types/lms';

const props = defineProps<{
    tenant: string;
    course: Course;
    rules: Rule[];
    enrollees: Enrollee[];
    people: PersonOption[];
    departments: string[];
    branches: string[];
    positions: string[];
    limits: Limits;
    bank: Question[];
    /** How many the person looking may move to the published version. */
    movable: number;
}>();

const actions = useCourseActions(props.tenant, () => props.course.id);
const chapter = useChapterForm(props.tenant, () => props.course.id);
const lesson = useLessonForm(props.tenant, () => props.limits);
const { asking, busy } = actions;

const page = usePage();
const refusal = computed(() => (page.props.errors as Record<string, string> | undefined)?.status);

const shown = computed(() => props.course.draft ?? props.course.published);
const published = computed(() => props.course.published_number !== null);
const history = computed(() => props.course.versions.filter((one) => one.status === 'published'));
const publications = computed(() =>
    history.value.map((one) => `versi ${one.number} (${formatDate(one.published_on ?? '')})`).join(', '),
);

function removeChapter(one: Chapter) {
    actions.confirm({
        title: 'Hapus bab ini?',
        description: `Bab "${one.title}" dan semua materinya dihapus dari draf.`,
        label: 'Hapus bab',
        destructive: true,
        run: () => actions.removeChapter(one.id),
    });
}

function removeLesson(one: Lesson) {
    actions.confirm({
        title: 'Hapus materi ini?',
        description: `"${one.title}" dihapus dari draf. Versi yang sudah terbit tidak berubah.`,
        label: 'Hapus materi',
        destructive: true,
        run: () => actions.removeLesson(one.id),
    });
}

function publish() {
    actions.confirm({
        title: 'Terbitkan versi ini?',
        description:
            'Sesudah terbit, isinya tidak bisa diubah. Penugasan baru mendapat versi ini. Yang sudah belajar tetap di versinya; yang belum selesai bisa Anda pindahkan sesudahnya.',
        label: 'Terbitkan',
        destructive: false,
        run: actions.publish,
    });
}

function moveLearners(version: number) {
    actions.confirm({
        title: `Pindahkan peserta ke versi ${version}?`,
        description: moveWarning(props.movable, version),
        label: 'Pindahkan',
        destructive: false,
        run: () => actions.moveLearners(version),
    });
}

function discard() {
    actions.confirm({
        title: 'Buang draf ini?',
        description: 'Perubahan di draf hilang. Versi yang terbit tetap ada.',
        label: 'Buang draf',
        destructive: true,
        run: actions.discard,
    });
}

function remove() {
    actions.confirm({
        title: 'Hapus kursus ini?',
        description: 'Kursus yang belum pernah terbit dihapus beserta bab, materi, dan berkasnya.',
        label: 'Hapus kursus',
        destructive: true,
        run: actions.remove,
    });
}

function cancel(one: Enrollee) {
    actions.confirm({
        title: 'Batalkan penugasan?',
        description: `${one.name} tidak lagi diminta mengikuti kursus ini. Aturan tidak akan menugaskannya lagi.`,
        label: 'Batalkan penugasan',
        destructive: true,
        run: () => actions.cancelEnrollment(one.id),
    });
}

function grant(one: Enrollee) {
    actions.confirm({
        title: 'Beri satu percobaan lagi?',
        description: `${one.name} boleh mengerjakan kuis sekali lagi.`,
        label: 'Beri percobaan',
        destructive: false,
        run: () => actions.grantAttempt(one.id, one.quiz?.allowed ?? 0),
    });
}

function removeRule(one: Rule) {
    actions.confirm({
        title: 'Hapus aturan ini?',
        description: 'Tidak ada yang ditugasi lagi lewat aturan ini. Yang sudah ditugasi tetap ditugasi.',
        label: 'Hapus aturan',
        destructive: true,
        run: () => actions.removeRule(one.id),
    });
}

const guide = {
    id: 'lms-course',
    tour: [
        {
            target: 'tindakan',
            title: 'Terbitkan dan versi',
            text: 'Draf diterbitkan di sini. Sesudah terbit, buat versi baru untuk mengubahnya.',
        },
        {
            target: 'pindah',
            title: 'Pindahkan ke versi baru',
            text: 'Peserta yang belum selesai di versi lama bisa dipindahkan. Mereka mengulang dari awal.',
        },
        {
            target: 'tab',
            title: 'Materi, kuis, penugasan, peserta',
            text: 'Susun materi dan kuisnya, tentukan siapa yang belajar, lalu pantau.',
        },
    ],
    steps: [
        'Di tab Materi, tambahkan bab lalu materinya. Video harus MP4; batas ukuran tertulis saat memilih berkas.',
        'Di tab Kuis, pilih soal dari bank, nilai lulus, dan batas percobaan. Kuis ikut terbit bersama versinya.',
        'Tekan Terbitkan. Versi terbit dibekukan; perubahan dibuat lewat versi baru.',
        'Sesudah versi baru terbit, yang belum selesai tetap di versi lama. Tombol Pindahkan peserta memindahkan mereka: mereka mengulang dari awal, tenggatnya tetap.',
        'Di tab Penugasan, pilih orangnya atau buat aturan per departemen, cabang, jabatan, atau orientasi.',
        'Di tab Peserta, lihat nilai, sertifikat, dan siapa yang terlambat; beri percobaan tambahan bila habis.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="shown?.title ?? 'Kursus'"
        :description="shown?.description || undefined"
        :back="{ href: lmsRoutes.courses, label: 'Kursus' }"
    >
        <template #actions>
            <div data-tour="tindakan" class="flex flex-wrap gap-2">
                <Button v-if="course.draft" :disabled="busy" @click="publish">
                    <SendIcon aria-hidden="true" />
                    Terbitkan
                </Button>
                <Button v-else :disabled="busy" @click="actions.newVersion">
                    <PlusIcon aria-hidden="true" />
                    Buat versi baru
                </Button>
                <Button
                    v-if="movable > 0 && course.published_number !== null"
                    variant="outline"
                    data-tour="pindah"
                    :disabled="busy"
                    @click="moveLearners(course.published_number)"
                >
                    <UsersIcon aria-hidden="true" />
                    Pindahkan {{ movable }} peserta ke versi {{ course.published_number }}
                </Button>
                <Button v-if="course.draft && published" variant="outline" :disabled="busy" @click="discard">
                    Buang draf
                </Button>
                <Button v-if="!published" variant="outline" :disabled="busy" @click="remove">Hapus kursus</Button>
                <Button v-else variant="outline" :disabled="busy" @click="actions.archive(!course.archived)">
                    <ArchiveRestoreIcon v-if="course.archived" aria-hidden="true" />
                    <ArchiveIcon v-else aria-hidden="true" />
                    {{ course.archived ? 'Pakai lagi' : 'Arsipkan' }}
                </Button>
            </div>
        </template>
    </PageHeader>

    <Notice v-if="refusal" tone="danger" class="mb-4">{{ refusal }}</Notice>
    <Notice v-if="course.draft && published" tone="info" class="mb-4">
        Draf versi {{ course.draft.number }}. Yang sedang belajar tetap di versinya; penugasan sesudah terbit mendapat
        versi baru.
    </Notice>

    <Tabs default-value="materi" data-tour="tab">
        <TabsList class="mb-4">
            <TabsTrigger value="materi">Materi</TabsTrigger>
            <TabsTrigger value="kuis">Kuis</TabsTrigger>
            <TabsTrigger value="penugasan">Penugasan</TabsTrigger>
            <TabsTrigger value="peserta">Peserta</TabsTrigger>
        </TabsList>
        <TabsContent value="materi" class="flex flex-col gap-4">
            <DetailsCard :tenant="tenant" :course="course" />
            <OutlineList
                :chapters="shown?.chapters ?? []"
                :editable="course.draft !== null"
                :busy="busy"
                @add-lesson="lesson.add"
                @rename-chapter="chapter.open"
                @remove-chapter="removeChapter"
                @move-chapter="actions.moveChapter"
                @change-lesson="(one) => lesson.change(one, 'edit')"
                @replace-file="(one) => lesson.change(one, 'file')"
                @remove-lesson="removeLesson"
                @move-lesson="actions.moveLesson"
            />
            <Button v-if="course.draft" variant="outline" class="self-start" @click="chapter.open()">
                <PlusIcon aria-hidden="true" />
                Tambah bab
            </Button>
            <p v-if="history.length" class="text-sm text-muted-foreground">Riwayat terbit: {{ publications }}.</p>
        </TabsContent>
        <TabsContent value="kuis">
            <QuizPanel :tenant="tenant" :course="course" :bank="bank" />
        </TabsContent>
        <TabsContent value="penugasan">
            <AssignmentPanel
                :tenant="tenant"
                :course="course.id"
                :published="published"
                :archived="course.archived"
                :rules="rules"
                :people="people"
                :departments="departments"
                :branches="branches"
                :positions="positions"
                :busy="busy"
                @remove-rule="removeRule"
            />
        </TabsContent>
        <TabsContent value="peserta">
            <EnrolleeList :enrollees="enrollees" :busy="busy" @cancel="cancel" @grant="grant" />
        </TabsContent>
    </Tabs>

    <ChapterDialog :editor="chapter" />
    <LessonDialog :editor="lesson" :limits="limits" />
    <ConfirmDialog
        :open="asking !== null"
        :title="asking?.title ?? ''"
        :description="asking?.description ?? ''"
        :confirm-label="asking?.label ?? ''"
        :destructive="asking?.destructive"
        :processing="busy"
        @update:open="(open) => !open && (asking = null)"
        @confirm="asking?.run()"
    />
</template>
