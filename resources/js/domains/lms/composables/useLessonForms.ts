import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { lmsRoutes } from '../api/lms';
import { fileProblem, hasFile } from '../schemas/lms';
import type { Lesson, LessonKind, Limits } from '../types/lms';

/** Naming a chapter: a new one of the course, or an existing one again. */
export function useChapterForm(tenant: string, course: () => number) {
    const form = useForm({ tenant, title: '' });
    const editing = ref(false);
    const chapter = ref<number | null>(null);

    function open(found: { id: number; title: string } | null = null) {
        chapter.value = found?.id ?? null;
        form.title = found?.title ?? '';
        form.clearErrors();
        editing.value = true;
    }

    function save() {
        const done = { preserveScroll: true, onSuccess: () => (editing.value = false) };
        if (chapter.value === null) form.post(lmsRoutes.chapters(course()), done);
        else form.put(lmsRoutes.chapter(chapter.value), done);
    }

    return { form, editing, chapter, open, save };
}

/**
 * A lesson being added, changed, or given another file. One dialog serves the three, since only one
 * can be open.
 */
export function useLessonForm(tenant: string, limits: () => Limits) {
    const form = useForm({
        tenant,
        kind: 'video' as LessonKind,
        title: '',
        body: '',
        url: '',
        file: null as File | null,
    });
    const editing = ref(false);
    const mode = ref<'add' | 'edit' | 'file'>('add');
    const chapter = ref(0);
    const lesson = ref(0);
    const problem = ref('');

    function start(as: typeof mode.value) {
        mode.value = as;
        form.clearErrors();
        problem.value = '';
        form.file = null;
        editing.value = true;
    }

    function add(to: number) {
        chapter.value = to;
        Object.assign(form, { kind: 'video', title: '', body: '', url: '' });
        start('add');
    }

    function change(found: Lesson, as: 'edit' | 'file') {
        lesson.value = found.id;
        Object.assign(form, { kind: found.kind, title: found.title, body: found.body ?? '', url: found.url ?? '' });
        start(as);
    }

    function save() {
        const done = { preserveScroll: true, onSuccess: () => (editing.value = false) };
        problem.value = '';
        if (mode.value !== 'edit' && hasFile(form.kind)) {
            problem.value = fileProblem(form.kind, form.file, limits()) ?? '';
            if (problem.value) return;
        }
        if (mode.value === 'add') {
            form.transform((data) => ({ ...data, file: hasFile(data.kind) ? data.file : null })).post(
                lmsRoutes.lessons(chapter.value),
                done,
            );
        } else if (mode.value === 'file') {
            form.transform((data) => ({ tenant, file: data.file })).post(lmsRoutes.lessonFile(lesson.value), done);
        } else {
            form.transform((data) => ({ tenant, title: data.title, body: data.body, url: data.url })).put(
                lmsRoutes.lesson(lesson.value),
                done,
            );
        }
    }

    return { form, editing, mode, problem, add, change, save };
}
