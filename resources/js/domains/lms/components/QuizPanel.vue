<script setup lang="ts">
import { Link, router, useForm, usePage } from '@inertiajs/vue3';
import { computed, ref, watch } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { Spinner } from '@/shared/components/ui/spinner';
import { lmsRoutes } from '../api/lms';
import { questionKindLabels } from '../schemas/lms';
import type { Course, Question } from '../types/lms';

/** The quiz of the draft, chosen from the bank, and what the published version asks. */
const props = defineProps<{ tenant: string; course: Course; bank: Question[] }>();

const starting = () => {
    const quiz = props.course.draft_quiz;
    const usable = new Set(props.bank.map((one) => one.id));

    return {
        tenant: props.tenant,
        pass_score: String(quiz?.pass_score ?? 70),
        max_attempts: String(quiz?.max_attempts ?? 3),
        time_limit_minutes: String(quiz?.time_limit_minutes ?? ''),
        draw: String(quiz?.draw ?? ''),
        question_ids: (quiz?.question_ids ?? []).filter((id) => usable.has(id)),
    };
};
const form = useForm(starting());
/** Questions of the saved quiz that were archived since: saving drops them. */
const gone = computed(() => {
    const usable = new Set(props.bank.map((one) => one.id));

    return (props.course.draft_quiz?.question_ids ?? []).filter((id) => !usable.has(id)).length;
});

// A draft made or thrown away on this page brings another quiz with it.
watch(
    () => props.course.draft?.number,
    () => {
        Object.assign(form, starting());
        form.clearErrors();
    },
);

const search = ref('');
const shown = computed(() => {
    const word = search.value.trim().toLowerCase();

    return props.bank.filter((one) => `${one.question} ${one.topic}`.toLowerCase().includes(word));
});

function choose(id: number, on: boolean) {
    form.question_ids = on ? [...form.question_ids, id] : form.question_ids.filter((one) => one !== id);
}

const save = () =>
    form
        .transform((data) => ({
            ...data,
            time_limit_minutes: data.time_limit_minutes === '' ? null : data.time_limit_minutes,
            draw: data.draw === '' ? null : data.draw,
        }))
        .put(lmsRoutes.courseQuiz(props.course.id), { preserveScroll: true });

const removing = ref(false);
const busy = ref(false);
function remove() {
    router.delete(lmsRoutes.courseQuiz(props.course.id), {
        data: { tenant: props.tenant },
        preserveScroll: true,
        onStart: () => (busy.value = true),
        onFinish: () => {
            busy.value = false;
            removing.value = false;
        },
        onSuccess: () => Object.assign(form, starting()),
    });
}

const page = usePage();
const refused = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const rules = computed(() => {
    const quiz = props.course.published_quiz;
    if (!quiz) return '';
    const asked = quiz.draw ?? quiz.questions.length;
    const limit = quiz.time_limit_minutes ? `${quiz.time_limit_minutes} menit` : 'tanpa batas waktu';

    return `Nilai lulus ${quiz.pass_score}%, ${asked} soal per percobaan, ${quiz.max_attempts} percobaan, ${limit}.`;
});
</script>

<template>
    <div class="flex min-w-0 flex-col gap-4">
        <Card v-if="course.draft">
            <CardHeader>
                <CardTitle>Kuis draf versi {{ course.draft.number }}</CardTitle>
                <CardDescription>
                    Kursus selesai bila semua materi ditandai dan kuisnya lulus. Tanpa kuis, cukup materinya.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <FormField
                            id="quiz-pass"
                            v-slot="field"
                            label="Nilai lulus (%)"
                            required
                            :error="form.errors.pass_score"
                        >
                            <Input
                                id="quiz-pass"
                                v-model="form.pass_score"
                                inputmode="numeric"
                                maxlength="3"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="quiz-attempts"
                            v-slot="field"
                            label="Batas percobaan"
                            required
                            :error="form.errors.max_attempts"
                        >
                            <Input
                                id="quiz-attempts"
                                v-model="form.max_attempts"
                                inputmode="numeric"
                                maxlength="2"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="quiz-time"
                            v-slot="field"
                            label="Batas waktu (menit)"
                            hint="Kosongkan bila tanpa batas."
                            :error="form.errors.time_limit_minutes"
                        >
                            <Input
                                id="quiz-time"
                                v-model="form.time_limit_minutes"
                                inputmode="numeric"
                                maxlength="3"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="quiz-draw"
                            v-slot="field"
                            label="Soal per percobaan"
                            hint="Kosongkan untuk semua soal terpilih."
                            :error="form.errors.draw"
                        >
                            <Input
                                id="quiz-draw"
                                v-model="form.draw"
                                inputmode="numeric"
                                maxlength="3"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <div role="group" aria-labelledby="quiz-questions" class="flex min-w-0 flex-col gap-2">
                        <p id="quiz-questions" class="text-sm font-medium">
                            Soal dari bank ({{ form.question_ids.length }} dipilih)
                        </p>
                        <p v-if="gone" class="text-sm text-muted-foreground">
                            {{ gone }} soal kuis ini sudah diarsipkan dan dilepas saat disimpan.
                        </p>
                        <p v-if="!bank.length" class="text-sm text-muted-foreground">
                            Bank soal masih kosong.
                            <Link :href="lmsRoutes.bank" class="underline">Buat soal dulu.</Link>
                        </p>
                        <template v-else>
                            <Input
                                v-model="search"
                                type="search"
                                aria-label="Cari soal di bank"
                                placeholder="Cari soal atau topik"
                            />
                            <ul class="max-h-80 divide-y overflow-y-auto rounded-md border px-3">
                                <li v-for="one in shown" :key="one.id" class="flex items-start gap-3 py-2">
                                    <Checkbox
                                        :id="`quiz-question-${one.id}`"
                                        class="mt-1"
                                        :model-value="form.question_ids.includes(one.id)"
                                        @update:model-value="(on) => choose(one.id, on === true)"
                                    />
                                    <Label
                                        :for="`quiz-question-${one.id}`"
                                        class="flex min-w-0 flex-col items-start gap-1 font-normal"
                                    >
                                        <span class="break-words">{{ one.question }}</span>
                                        <span class="text-xs text-muted-foreground">
                                            {{ questionKindLabels[one.kind] }}
                                            <template v-if="one.topic"> · {{ one.topic }}</template>
                                        </span>
                                    </Label>
                                </li>
                                <li v-if="!shown.length" class="py-2 text-sm text-muted-foreground">
                                    Tidak ada yang cocok.
                                </li>
                            </ul>
                        </template>
                        <p
                            v-if="form.errors.question_ids || refused.status"
                            role="alert"
                            class="text-sm text-destructive"
                        >
                            {{ form.errors.question_ids || refused.status }}
                        </p>
                    </div>
                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" variant="outline" :disabled="form.processing">
                            <Spinner v-if="form.processing" />
                            Simpan kuis
                        </Button>
                        <Button
                            v-if="course.draft_quiz"
                            type="button"
                            variant="ghost"
                            :disabled="busy"
                            @click="removing = true"
                        >
                            Hapus kuis dari draf
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>

        <Card v-if="course.published">
            <CardHeader>
                <CardTitle>Kuis versi terbit {{ course.published.number }}</CardTitle>
                <CardDescription>
                    {{ course.published_quiz ? rules : 'Versi ini tanpa kuis.' }}
                    <template v-if="!course.draft"> Buat versi baru untuk mengubahnya.</template>
                </CardDescription>
            </CardHeader>
            <CardContent v-if="course.published_quiz">
                <ol class="divide-y">
                    <li v-for="one in course.published_quiz.questions" :key="one.id" class="flex flex-col gap-1 py-2">
                        <span class="break-words">{{ one.question }}</span>
                        <span class="flex flex-wrap gap-1">
                            <Badge
                                v-for="(option, at) in one.options"
                                :key="at"
                                :variant="at === one.correct ? 'secondary' : 'outline'"
                                class="h-auto whitespace-normal"
                            >
                                {{ option }}<template v-if="at === one.correct"> (benar)</template>
                            </Badge>
                        </span>
                    </li>
                </ol>
            </CardContent>
        </Card>
    </div>

    <ConfirmDialog
        :open="removing"
        title="Hapus kuis dari draf?"
        description="Versi baru terbit tanpa kuis. Soalnya tetap ada di bank."
        confirm-label="Hapus kuis"
        destructive
        :processing="busy"
        @update:open="(open) => (removing = open)"
        @confirm="remove"
    />
</template>
