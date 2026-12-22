import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { lmsRoutes } from '../api/lms';
import { MAX_OPTIONS } from '../schemas/lms';
import type { Question, QuestionKind } from '../types/lms';

/** The dialog that writes a new question of the bank, or changes one. */
export function useQuestionForm(tenant: string) {
    const form = useForm({
        tenant,
        kind: 'choice' as QuestionKind,
        topic: '',
        question: '',
        options: ['', ''] as string[],
        /** The place of the right answer, as the radio group holds it. */
        correct: '',
        client_key: '',
    });
    const editing = ref(false);
    const changing = ref<number | null>(null);
    const problem = ref<{ question?: string; options?: string; correct?: string }>({});

    function fill(question: Question | null, topic = '') {
        form.reset();
        form.clearErrors();
        problem.value = {};
        changing.value = question?.id ?? null;
        form.kind = question?.kind ?? 'choice';
        form.topic = question?.topic ?? topic;
        form.question = question?.question ?? '';
        form.options = question?.kind === 'choice' ? [...question.options] : ['', ''];
        form.correct = question ? String(question.correct) : '';
        form.client_key = Math.random().toString(36).slice(2) + Date.now().toString(36);
        editing.value = true;
    }

    function setKind(kind: QuestionKind) {
        form.kind = kind;
        form.correct = '';
    }

    function addOption() {
        if (form.options.length < MAX_OPTIONS) form.options.push('');
    }

    function removeOption(at: number) {
        if (form.options.length <= 2) return;
        form.options.splice(at, 1);
        const correct = Number(form.correct);
        if (form.correct !== '' && correct === at) form.correct = '';
        else if (form.correct !== '' && correct > at) form.correct = String(correct - 1);
    }

    function save() {
        problem.value = {
            question: form.question.trim() ? undefined : 'Tulis soalnya.',
            options:
                form.kind === 'choice' && form.options.some((option) => !option.trim())
                    ? 'Isi semua pilihan, atau hapus yang kosong.'
                    : undefined,
            correct: form.correct === '' ? 'Tandai jawaban yang benar.' : undefined,
        };
        if (Object.values(problem.value).some(Boolean)) return;

        const request = form.transform((data) => ({
            ...data,
            options: data.kind === 'choice' ? data.options : [],
            correct: Number(data.correct),
        }));
        const done = { preserveScroll: true, onSuccess: () => (editing.value = false) };
        if (changing.value === null) request.post(lmsRoutes.bank, done);
        else request.put(lmsRoutes.question(changing.value), done);
    }

    return { form, editing, changing, problem, fill, setKind, addOption, removeOption, save };
}
