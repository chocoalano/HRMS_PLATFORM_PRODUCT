<script setup lang="ts">
import { router, usePage } from '@inertiajs/vue3';
import { ListChecksIcon, PlusIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { lmsRoutes } from '../../api/lms';
import QuestionDialog from '../../components/QuestionDialog.vue';
import { useQuestionForm } from '../../composables/useQuestionForm';
import { questionKindLabels } from '../../schemas/lms';
import type { Question } from '../../types/lms';

const props = defineProps<{ tenant: string; questions: Question[] }>();

const editor = useQuestionForm(props.tenant);
const search = ref('');
const shown = computed(() => {
    const word = search.value.trim().toLowerCase();

    return props.questions.filter((one) => `${one.question} ${one.topic}`.toLowerCase().includes(word));
});

const page = usePage();
const refusal = computed(() => (page.props.errors as Record<string, string> | undefined)?.status);

const busy = ref(false);
function archive(question: Question) {
    router.put(
        lmsRoutes.questionArchival(question.id),
        { tenant: props.tenant, archived: !question.archived },
        {
            preserveScroll: true,
            preserveState: true,
            onStart: () => (busy.value = true),
            onFinish: () => (busy.value = false),
        },
    );
}

const guide = {
    id: 'lms-bank',
    tour: [
        { target: 'tambah', title: 'Soal baru', text: 'Tulis soal pilihan ganda atau benar salah.' },
        { target: 'soal', title: 'Bank soal', text: 'Soal di sini dipilih untuk kuis tiap kursus.' },
    ],
    steps: [
        'Tambahkan soal, tandai jawaban yang benar, beri topik agar mudah dicari.',
        'Buka kursus, tab Kuis, lalu pilih soal yang dipakai.',
        'Arsipkan soal yang tidak dipakai lagi. Kuis yang sudah terbit tetap memakai salinannya sendiri.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Bank soal"
        description="Soal untuk kuis. Jawaban benar hanya terlihat oleh pengelola pembelajaran."
    >
        <template #actions>
            <Button data-tour="tambah" @click="editor.fill(null)">
                <PlusIcon aria-hidden="true" />
                Soal baru
            </Button>
        </template>
    </PageHeader>

    <Notice v-if="refusal" tone="danger" class="mb-4">{{ refusal }}</Notice>

    <div data-tour="soal" class="flex min-w-0 flex-col gap-3">
        <Empty v-if="!questions.length">
            <EmptyHeader>
                <EmptyMedia variant="icon"><ListChecksIcon /></EmptyMedia>
                <EmptyTitle>Belum ada soal</EmptyTitle>
                <EmptyDescription>Buat soal pertama, lalu pakai di kuis kursus.</EmptyDescription>
            </EmptyHeader>
        </Empty>
        <template v-else>
            <Input v-model="search" type="search" aria-label="Cari soal" placeholder="Cari soal atau topik" />
            <Card>
                <CardContent>
                    <ul class="divide-y">
                        <li v-for="one in shown" :key="one.id" class="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
                            <div class="flex flex-wrap items-center gap-1">
                                <Badge variant="outline">{{ questionKindLabels[one.kind] }}</Badge>
                                <Badge v-if="one.topic" variant="secondary">{{ one.topic }}</Badge>
                                <Badge v-if="one.archived" variant="destructive">Diarsipkan</Badge>
                            </div>
                            <p class="font-medium break-words whitespace-pre-line">{{ one.question }}</p>
                            <ul class="flex flex-col gap-1 text-sm">
                                <li
                                    v-for="(option, at) in one.options"
                                    :key="at"
                                    class="break-words"
                                    :class="at === one.correct ? 'font-medium' : 'text-muted-foreground'"
                                >
                                    {{ option }}
                                    <span v-if="at === one.correct">(benar)</span>
                                </li>
                            </ul>
                            <div class="flex flex-wrap gap-2">
                                <Button
                                    size="sm"
                                    variant="outline"
                                    :aria-label="`Ubah soal ${one.question}`"
                                    @click="editor.fill(one)"
                                >
                                    Ubah
                                </Button>
                                <Button
                                    size="sm"
                                    variant="ghost"
                                    :disabled="busy"
                                    :aria-label="`${one.archived ? 'Pakai lagi' : 'Arsipkan'} soal ${one.question}`"
                                    @click="archive(one)"
                                >
                                    {{ one.archived ? 'Pakai lagi' : 'Arsipkan' }}
                                </Button>
                            </div>
                        </li>
                        <li v-if="!shown.length" class="py-2 text-sm text-muted-foreground">Tidak ada yang cocok.</li>
                    </ul>
                </CardContent>
            </Card>
        </template>
    </div>

    <QuestionDialog :editor="editor" />
</template>
