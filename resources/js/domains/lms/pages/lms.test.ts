/** What the learning pages show, what their forms send, and what the player reports. */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createRenderer, createSSRApp, effectScope, h, nextTick, reactive, type Component } from 'vue';
import { renderToString } from 'vue/server-renderer';

import LessonContent from '../components/LessonContent.vue';
import { useEnrollmentForm, useRuleForm } from '../composables/useAssignment';
import { useCourseActions } from '../composables/useCourseActions';
import { useCourseForm } from '../composables/useCourseForm';
import { heartbeat } from '../composables/useHeartbeat';
import { useLessonForm } from '../composables/useLessonForms';
import { useQuestionForm } from '../composables/useQuestionForm';
import { useQuizSitting } from '../composables/useQuizSitting';
import {
    fileProblem,
    formatBytes,
    formatClock,
    formatDuration,
    moveWarning,
    percent,
    quizSummary,
    webLink,
} from '../schemas/lms';
import type { Course, Lesson, Limits, Player, Question, Report, Sitting } from '../types/lms';
import CertificatesPage from './lms/Certificates.vue';
import CourseEditorPage from './lms/CourseEditor.vue';
import CoursesPage from './lms/Courses.vue';
import MyLearningPage from './lms/MyLearning.vue';
import PlayerPage from './lms/Player.vue';
import QuestionBankPage from './lms/QuestionBank.vue';
import QuizPage from './lms/Quiz.vue';
import ReportsPage from './lms/Reports.vue';

const sent = vi.hoisted(() => [] as { verb: string; url: string; data: Record<string, unknown> }[]);
const shared = vi.hoisted(() => ({ errors: {} as Record<string, string> }));
/** What each visit was told to call when it starts and ends. */
const visits = vi.hoisted(() => [] as { onStart?: () => void; onFinish?: () => void }[]);

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent, h: draw, reactive } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({
            props: { href: { type: String, default: '' } },
            setup:
                (props, { slots }) =>
                () =>
                    draw('a', { href: props.href }, slots.default?.()),
        }),
        router: {
            post: (url: string, data: Record<string, unknown>, options: (typeof visits)[number] = {}) => {
                sent.push({ verb: 'post', url, data });
                visits.push(options);
            },
            put: (url: string, data: Record<string, unknown>) => sent.push({ verb: 'put', url, data }),
            delete: (url: string, options: { data: Record<string, unknown> }) =>
                sent.push({ verb: 'delete', url, data: options.data }),
            reload: (options: Record<string, unknown>) => sent.push({ verb: 'reload', url: '', data: options }),
        },
        usePage: () => ({ flash: {}, props: { errors: shared.errors } }),
        useForm: (fields: Record<string, unknown>) => {
            let shape = (data: Record<string, unknown>) => data;
            const form: Record<string, any> = reactive({
                ...fields,
                errors: {},
                processing: false,
                progress: null,
                clearErrors: vi.fn(),
                reset: () => Object.assign(form, fields),
                transform(next: typeof shape) {
                    shape = next;

                    return form;
                },
            });
            const send = (verb: string) => (url: string) => {
                const data = Object.fromEntries(Object.keys(fields).map((key) => [key, form[key]]));
                sent.push({ verb, url, data: shape(data) });
            };
            form.post = send('post');
            form.put = send('put');

            return form;
        },
    };
});

async function html(page: Component, props: Record<string, unknown>) {
    return (await renderToString(createSSRApp({ render: () => h(page, props) }))).replace(/<!--.*?-->/g, '');
}

async function text(page: Component, props: Record<string, unknown>) {
    return (await html(page, props)).replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ');
}

const limits: Limits = { video: 200 * 1024 * 1024, pdf: 25 * 1024 * 1024, presentation: 50 * 1024 * 1024 };

const lesson = (over: Partial<Lesson>): Lesson => ({
    id: 7,
    kind: 'text',
    title: 'Materi',
    body: null,
    url: null,
    file: null,
    ...over,
});

const course: Course = {
    id: 3,
    mandatory: true,
    due_days: 14,
    certificate: true,
    validity_months: 12,
    renew_days: 30,
    draft_quiz: null,
    published_quiz: null,
    archived: false,
    published_number: 1,
    draft: {
        number: 2,
        title: 'K3 Dasar',
        description: 'Untuk semua',
        chapters: [{ id: 5, title: 'Pengantar', lessons: [lesson({ title: 'Ringkasan' })] }],
    },
    published: null,
    versions: [
        { number: 2, status: 'draft', published_on: null },
        { number: 1, status: 'published', published_on: '2026-12-14' },
    ],
};

beforeEach(() => {
    sent.length = 0;
    shared.errors = {};
});

describe('the pages', () => {
    it('lists courses with where each stands', async () => {
        const row = {
            id: 1,
            title: 'K3 Dasar',
            version: 2,
            has_draft: true,
            published: true,
            archived: false,
            mandatory: true,
            due_days: 14,
            enrolled: 3,
            completed: 1,
        };
        const shown = await text(CoursesPage, { tenant: 't', courses: [row] });

        expect(shown).toContain('K3 Dasar');
        expect(shown).toContain('3 peserta · 1 selesai · tenggat 14 hari');
        expect(shown).toContain('Terbit versi 1');
        expect(shown).toContain('Ada draf');
        expect(shown).toContain('Wajib');
        expect(await text(CoursesPage, { tenant: 't', courses: [] })).toContain('Belum ada kursus');
    });

    it('shows the draft in the editor, and why a change was refused', async () => {
        shared.errors = { status: 'Ada bab tanpa materi.' };
        const shown = await text(CourseEditorPage, {
            tenant: 't',
            course,
            rules: [],
            enrollees: [],
            people: [],
            departments: [],
            branches: [],
            positions: [],
            limits,
            bank: [],
            movable: 0,
        });

        expect(shown).toContain('Ada bab tanpa materi.');
        expect(shown).toContain('1. Pengantar');
        expect(shown).toContain('Ringkasan');
        expect(shown).toContain('Terbitkan');
        expect(shown).toContain('Buang draf');
        expect(shown).toContain('Draf versi 2');
        expect(shown).not.toContain('Hapus kursus');
        // The server refuses more than 180 days (`MAX_RENEW_DAYS`), so the hint says so.
        expect(shown).toContain('dan tidak lebih dari 180 hari');
    });

    it('offers to move those still on an older version, only while there are some', async () => {
        const props = {
            tenant: 't',
            course: { ...course, published_number: 2 },
            rules: [],
            enrollees: [],
            people: [],
            departments: [],
            branches: [],
            positions: [],
            limits,
            bank: [],
        };

        expect(await text(CourseEditorPage, { ...props, movable: 3 })).toContain('Pindahkan 3 peserta ke versi 2');
        expect(await text(CourseEditorPage, { ...props, movable: 0 })).not.toContain('peserta ke versi');
    });

    it('says before moving how many, and that they start over', () => {
        const said = moveWarning(3, 2);

        expect(said).toContain('3 peserta yang belum selesai akan dipindahkan ke versi 2');
        expect(said).toContain('mengulang dari awal');
        expect(said).toContain('Tenggat tidak berubah');
    });

    it('tells a person what is theirs to study', async () => {
        const row = {
            id: 9,
            title: 'Etika',
            description: '',
            mandatory: true,
            version: 1,
            assigned_on: '2026-12-14',
            due_on: '2026-12-28',
            completed_on: null,
            status: 'overdue',
            done: 1,
            total: 2,
            seconds: 125,
            round: 2,
            renewal: true,
            quiz: { used: 1, allowed: 3, best: 50, passed: false, exhausted: false },
            certificate_id: null,
        };
        const shown = await text(MyLearningPage, { courses: [row], linked: true });

        expect(shown).toContain('Terlambat');
        expect(shown).toContain('Sertifikasi ulang');
        expect(shown).toContain('Kuis: 1 dari 3 percobaan, nilai terbaik 50%');
        expect(shown).toContain('1/2 materi · waktu belajar 2 menit · tenggat 28 Desember 2026');
        expect(await text(MyLearningPage, { courses: [], linked: false })).toContain('Belum terhubung');
    });

    it('plays a video from its own address and lists every lesson', async () => {
        const enrollment: Player = {
            id: 9,
            title: 'Etika',
            description: '',
            mandatory: false,
            due_on: null,
            completed_on: null,
            chapters: [
                {
                    id: 1,
                    title: 'Bab',
                    lessons: [
                        { id: 7, kind: 'video', title: 'Sambutan', done: false },
                        { id: 8, kind: 'text', title: 'Penutup', done: true },
                    ],
                },
            ],
            lesson: {
                ...lesson({ kind: 'video', title: 'Sambutan', file: { name: 'a.mp4', size: 10 } }),
                done: false,
                seconds: 0,
            },
            quiz: { used: 0, allowed: 2, best: null, passed: false, exhausted: false },
        };
        const page = await html(PlayerPage, { tenant: 't', enrollment, beat_every: 30 });

        expect(page).toContain('<video');
        expect(page).toContain('src="/lms/lessons/7/file"');
        expect(page).toContain('href="/lms/learning/9?lesson=8"');
        expect(page).toContain('Daftar materi (1/2)');
        expect(page).toContain('href="/lms/learning/9/quiz"');
        expect(page).toContain('Kuis terbuka sesudah semua materi ditandai selesai.');
        // Finishing waits until the server has noted the lesson as opened.
        expect(page).toMatch(/<button[^>]*disabled[^>]*>(?:(?!<\/button>).)*Tandai selesai/s);
    });
});

const sitting = (over: Partial<Sitting> = {}): Sitting => ({
    enrollment_id: 9,
    title: 'Etika',
    pass_score: 70,
    time_limit_minutes: 10,
    questions: 2,
    standing: { used: 1, allowed: 3, best: null, passed: false, exhausted: false },
    lessons_done: true,
    completed_on: null,
    running: {
        id: 4,
        number: 1,
        remaining_seconds: 65,
        questions: [
            { item: 11, kind: 'choice', question: 'Warna APAR?', options: ['Merah', 'Biru'] },
            { item: 12, kind: 'boolean', question: 'Diperiksa?', options: ['Benar', 'Salah'] },
        ],
    },
    past: [],
    ...over,
});

const question: Question = {
    id: 1,
    kind: 'choice',
    topic: 'K3',
    question: 'Warna APAR?',
    options: ['Biru', 'Merah'],
    correct: 1,
    archived: false,
};

/** The written guide names the button too, so only a real button counts. */
const startButton = /<button[^>]*>(?:(?!<\/button>).)*Mulai percobaan/s;

describe('the quiz', () => {
    it('asks the running attempt with the time left', async () => {
        const shown = await text(QuizPage, { tenant: 't', quiz: sitting() });

        expect(shown).toContain('Sisa waktu 1:05');
        expect(shown).toContain('1. Warna APAR?');
        expect(shown).toContain('2 soal belum dijawab');
        expect(shown).toContain('Kirim jawaban');
        expect(await html(QuizPage, { tenant: 't', quiz: sitting() })).not.toMatch(startButton);
    });

    it('offers only what can be done now', async () => {
        const idle = { running: null };
        expect(await html(QuizPage, { tenant: 't', quiz: sitting(idle) })).toMatch(startButton);
        expect(await text(QuizPage, { tenant: 't', quiz: sitting({ ...idle, lessons_done: false }) })).toContain(
            'Kuis terbuka sesudah semua materi',
        );
        const spent = sitting({
            ...idle,
            standing: { used: 3, allowed: 3, best: 50, passed: false, exhausted: true },
            past: [{ number: 3, expired: true, percent: 0, passed: false, on: '2026-12-14' }],
        });
        const shown = await text(QuizPage, { tenant: 't', quiz: spent });
        expect(shown).toContain('Percobaan Anda sudah habis');
        expect(shown).toContain('nilai 0% · waktu habis');
        expect(await html(QuizPage, { tenant: 't', quiz: spent })).not.toMatch(startButton);
    });

    it('sends the places chosen, once, when the time runs out', async () => {
        vi.useFakeTimers();
        vi.stubGlobal('window', {});
        const scope = effectScope();
        const quiz = reactive(sitting());
        const taking = scope.run(() => useQuizSitting('t', () => quiz))!;
        taking.chosen[11] = '1';
        expect(taking.unanswered.value).toBe(1);

        await vi.advanceTimersByTimeAsync(64_000);
        expect(sent).toEqual([]);
        await vi.advanceTimersByTimeAsync(10_000);

        expect(sent).toEqual([
            {
                verb: 'post',
                url: '/lms/learning/9/quiz/attempts/4/submission',
                data: { tenant: 't', answers: [{ item: 11, choice: 1 }] },
            },
        ]);
        scope.stop();
        vi.useRealTimers();
        vi.unstubAllGlobals();
    });

    it('says where someone is in one line', () => {
        const standing = { used: 0, allowed: 2, best: null, passed: false, exhausted: false };

        expect(quizSummary(standing)).toBe('Kuis: belum dicoba');
        expect(quizSummary({ ...standing, used: 1, best: 80, passed: true })).toBe(
            'Kuis lulus, nilai terbaik 80% (1 dari 2 percobaan)',
        );
        expect(quizSummary({ ...standing, used: 2, best: 40, exhausted: true })).toBe(
            'Kuis belum lulus, percobaan habis, nilai terbaik 40%',
        );
        expect(formatClock(600)).toBe('10:00');
        expect(formatClock(-3)).toBe('0:00');
    });
});

/** Runs a composable inside a mounted component, which draws nothing. */
function mounted<T>(use: () => T) {
    let used!: T;
    const nothing = () => ({});
    const app = createRenderer<object, object>({
        createElement: nothing,
        createText: nothing,
        createComment: nothing,
        insert: () => {},
        remove: () => {},
        setText: () => {},
        setElementText: () => {},
        parentNode: () => null,
        nextSibling: () => null,
        patchProp: () => {},
    }).createApp({
        setup() {
            used = use();

            return () => null;
        },
    });
    app.mount({});

    return { used, app };
}

describe('the quiz clock', () => {
    beforeEach(() => {
        vi.useFakeTimers();
        vi.stubGlobal('window', {});
    });

    afterEach(() => {
        vi.useRealTimers();
        vi.unstubAllGlobals();
    });

    const submissions = () => sent.filter((one) => one.verb === 'post');

    it('asks the server for the time left again when the page comes back', async () => {
        // What Back restores: the time that was left when the page was first opened.
        const quiz = reactive(sitting());
        const { used: taking, app } = mounted(() => useQuizSitting('t', () => quiz));
        expect(sent).toEqual([{ verb: 'reload', url: '', data: { only: ['quiz'] } }]);
        taking.chosen[11] = '1';

        quiz.running!.remaining_seconds = 20;
        await nextTick();
        expect(taking.left.value).toBe(20);
        expect(taking.chosen[11]).toBe('1');
        await vi.advanceTimersByTimeAsync(21_000);
        expect(submissions()).toHaveLength(1);

        // Another attempt starts with nothing chosen.
        quiz.running = { ...quiz.running!, id: 5, remaining_seconds: 600 };
        await nextTick();
        expect(taking.chosen[11]).toBeUndefined();
        expect(taking.left.value).toBe(600);
        app.unmount();

        sent.length = 0;
        mounted(() => useQuizSitting('t', () => sitting({ running: null }))).app.unmount();
        expect(sent).toEqual([]);
    });

    it('keeps counting when the answers did not get there, and tries again at the end', async () => {
        const scope = effectScope();
        const quiz = reactive(sitting());
        const taking = scope.run(() => useQuizSitting('t', () => quiz))!;
        /** The visit ends with the page as it was: nothing arrived. */
        const fail = () => {
            visits.at(-1)!.onStart?.();
            visits.at(-1)!.onFinish?.();
        };

        taking.send();
        fail();
        await vi.advanceTimersByTimeAsync(5_000);
        expect(taking.left.value).toBe(60);
        await vi.advanceTimersByTimeAsync(60_000);
        expect(submissions()).toHaveLength(2);

        // With no time left it asks again, but not every second.
        fail();
        await vi.advanceTimersByTimeAsync(3_000);
        expect(submissions()).toHaveLength(2);
        await vi.advanceTimersByTimeAsync(3_000);
        expect(submissions()).toHaveLength(3);

        // Nothing is sent once the page is gone, though the visit ends after it.
        scope.stop();
        fail();
        await vi.advanceTimersByTimeAsync(60_000);
        expect(submissions()).toHaveLength(3);
    });
});

describe('the question bank', () => {
    it('marks the right answer for whoever keeps learning', async () => {
        const shown = await text(QuestionBankPage, { tenant: 't', questions: [question] });

        expect(shown).toContain('Merah (benar)');
        expect(shown).not.toContain('Biru (benar)');
        expect(await text(QuestionBankPage, { tenant: 't', questions: [] })).toContain('Belum ada soal');
    });

    it('asks for the right answer before sending, and sends a true-or-false without options', () => {
        const editor = useQuestionForm('t');
        editor.fill(null);
        editor.form.question = 'Diperiksa?';
        editor.setKind('boolean');
        editor.save();
        expect(editor.problem.value.correct).toBe('Tandai jawaban yang benar.');
        expect(sent).toEqual([]);
        editor.form.correct = '0';
        editor.save();
        expect(sent[0]).toMatchObject({
            verb: 'post',
            url: '/lms/question-bank',
            data: { tenant: 't', kind: 'boolean', options: [], correct: 0 },
        });

        editor.fill({ ...question, options: ['a', 'b', 'c'], correct: 2 });
        editor.removeOption(0);
        editor.save();
        expect(sent[1]).toMatchObject({
            verb: 'put',
            url: '/lms/questions/1',
            data: { correct: 1, options: ['b', 'c'] },
        });
    });
});

describe('the certificates and reports', () => {
    const certificate = {
        id: 5,
        serial: 'ABCD-EFGH-IJKL-MNOP',
        employee_name: 'Budi',
        employee_number: 'E-1',
        course: 'K3',
        version: 1,
        score: 80,
        issued_on: '2026-12-14',
        expires_on: '2027-12-14',
        expired: false,
    };

    it('lists a certificate with its serial and its download', async () => {
        const page = await html(CertificatesPage, {
            certificates: [certificate],
            searches: false,
            serial: null,
            found: null,
        });

        expect(page).toContain('ABCD-EFGH-IJKL-MNOP');
        expect(page).toContain('href="/lms/certificates/5/file"');
        expect(page).not.toContain('Periksa nomor seri');
        const searched = await text(CertificatesPage, {
            certificates: [],
            searches: true,
            serial: 'XXXX',
            found: null,
        });
        expect(searched).toContain('Tidak ada sertifikat dengan nomor XXXX.');
    });

    const report: Report = {
        courses: [{ course_id: 1, title: 'K3', assigned: 4, completed: 1, overdue: 1, rate: 25 }],
        quizzes: [],
        people: [],
        departments: [],
        records: [],
        expiring: [],
    };

    it('shows a section with its file, or why there is nothing', async () => {
        const page = await html(ReportsPage, { company: false, has_audience: true, report });

        expect(page).toContain('href="/lms/reports/courses"');
        expect(page).toContain('Tim Anda hari ini.');
        expect(page.replace(/\s+/g, ' ')).toContain('1 dari 4 selesai (25%)');
        expect(await text(ReportsPage, { company: false, has_audience: false, report })).toContain(
            'Belum ada yang bisa dilaporkan',
        );
    });
});

describe('what a lesson holds', () => {
    it('never reads a text lesson as markup', async () => {
        const body = '<img src=x onerror=alert(1)>\nBaris kedua';
        const page = await html(LessonContent, { lesson: lesson({ body }) });

        expect(page).toContain('&lt;img src=x onerror=alert(1)&gt;');
        expect(page).not.toContain('<img');
    });

    it('links only to a web address, in another tab', async () => {
        const safe = await html(LessonContent, { lesson: lesson({ kind: 'link', url: 'https://example.com/a' }) });
        expect(safe).toContain('href="https://example.com/a"');
        expect(safe).toContain('target="_blank"');
        expect(safe).toContain('rel="noopener noreferrer"');

        const unsafe = await html(LessonContent, { lesson: lesson({ kind: 'link', url: 'javascript:alert(1)' }) });
        expect(unsafe).not.toContain('href=');
        expect(webLink('data:text/html,x')).toBeNull();
    });
});

describe('the forms', () => {
    const file = (size: number) => ({ name: 'x.mp4', size }) as File;

    it('says a file is too large before sending it', () => {
        expect(fileProblem('pdf', file(limits.pdf + 1), limits)).toContain('melebihi batas 25 MB');
        expect(fileProblem('pdf', file(limits.pdf), limits)).toBeUndefined();

        const editor = useLessonForm('t', () => limits);
        editor.add(5);
        editor.form.title = 'Sambutan';
        editor.save();
        expect(editor.problem.value).toBe('Pilih berkas materinya.');
        editor.form.file = file(limits.video + 1);
        editor.save();
        expect(editor.problem.value).toContain('melebihi batas 200 MB');
        expect(sent).toEqual([]);

        editor.form.file = file(10);
        editor.save();
        expect(sent[0]).toMatchObject({
            verb: 'post',
            url: '/lms/chapters/5/lessons',
            data: { tenant: 't', kind: 'video', title: 'Sambutan' },
        });
    });

    it('sends no file with a text lesson, and replaces a file on its own', () => {
        const editor = useLessonForm('t', () => limits);
        editor.add(5);
        Object.assign(editor.form, { kind: 'text', title: 'Catatan', body: 'Isi', file: file(10) });
        editor.save();
        expect(sent[0].data.file).toBeNull();

        editor.change(lesson({ id: 7, title: 'Lama', body: 'Isi' }), 'edit');
        editor.form.title = 'Baru';
        editor.save();
        expect(sent[1]).toEqual({
            verb: 'put',
            url: '/lms/lessons/7',
            data: { tenant: 't', title: 'Baru', body: 'Isi', url: '' },
        });

        editor.change(lesson({ id: 7, kind: 'pdf' }), 'file');
        editor.form.file = file(20);
        editor.save();
        expect(sent[2]).toMatchObject({ verb: 'post', url: '/lms/lessons/7/file', data: { tenant: 't' } });
    });

    it('sends the workspace with every course change', () => {
        const form = useCourseForm('t');
        form.open();
        form.save();
        expect(sent).toEqual([]);
        expect(form.problem.value).toBe('Isi judul kursusnya.');
        form.form.title = 'K3';
        form.save();
        expect(sent[0].data).toMatchObject({ tenant: 't', title: 'K3', due_days: null });
        expect(sent[0].data.client_key).not.toBe('');

        const actions = useCourseActions('t', () => 3);
        actions.grantAttempt(9, 2);
        expect(sent.pop()).toEqual({
            verb: 'post',
            url: '/lms/enrollments/9/attempts',
            data: { tenant: 't', allowed: 2 },
        });
        actions.moveLearners(2);
        expect(sent.pop()).toEqual({
            verb: 'post',
            url: '/lms/courses/3/version-moves',
            data: { tenant: 't', version: 2 },
        });
        actions.publish();
        actions.discard();
        actions.moveLesson(7, true);
        expect(sent.slice(1)).toEqual([
            { verb: 'post', url: '/lms/courses/3/publication', data: { tenant: 't' } },
            { verb: 'delete', url: '/lms/courses/3/versions/draft', data: { tenant: 't' } },
            { verb: 'put', url: '/lms/lessons/7/position', data: { tenant: 't', up: true } },
        ]);
    });

    it('sends a rule with only what its kind needs', () => {
        const rule = useRuleForm('t', () => 3);
        rule.form.value = 'Operasional';
        rule.save();
        rule.choose('new_hire');
        rule.save();
        const manual = useEnrollmentForm('t', () => 3);
        manual.form.employee_ids = [4];
        manual.save();

        expect(sent.map((one) => one.data)).toEqual([
            { tenant: 't', kind: 'department', value: 'Operasional', joined_since: null },
            { tenant: 't', kind: 'new_hire', value: null, joined_since: null },
            { tenant: 't', employee_ids: [4], due_on: null },
        ]);
    });

    it('writes sizes and times as people read them', () => {
        expect(formatBytes(limits.video)).toBe('200 MB');
        expect(formatBytes(1536 * 1024)).toBe('1,5 MB');
        expect(formatDuration(0)).toBe('belum ada');
        expect(formatDuration(40)).toBe('kurang dari 1 menit');
        expect(formatDuration(3900)).toBe('1 jam 5 menit');
        expect(percent(1, 3)).toBe(33);
        expect(percent(0, 0)).toBe(0);
    });
});

describe('the study heartbeat', () => {
    const page = {
        visibilityState: 'visible',
        activeElement: null as { tagName: string } | null,
        focused: true,
        hasFocus: () => page.focused,
        querySelector: () => ({ content: 'token' }),
    };
    let asked: { url: string; init: RequestInit }[] = [];
    let status = 200;

    beforeEach(() => {
        asked = [];
        status = 200;
        Object.assign(page, { visibilityState: 'visible', activeElement: null, focused: true });
        vi.useFakeTimers();
        vi.stubGlobal('document', page);
        vi.stubGlobal('window', { addEventListener: () => {}, removeEventListener: () => {} });
        vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
            asked.push({ url, init });

            return { ok: status === 200, status, json: async () => ({ seconds: asked.length * 30 }) };
        });
    });

    afterEach(() => {
        vi.useRealTimers();
        vi.unstubAllGlobals();
    });

    const start = async (playing = () => false) => {
        const heard: number[] = [];
        const beating = heartbeat({
            url: () => '/beat',
            tenant: 't',
            every: 30,
            playing,
            onSeconds: (_, seconds) => heard.push(seconds),
        });
        await beating.start();

        return { beating, heard };
    };

    it('reports when the lesson opens and while the person is there, saying nothing of how long', async () => {
        const { beating, heard } = await start();
        await vi.advanceTimersByTimeAsync(60_000);

        expect(asked).toHaveLength(3);
        expect(heard).toEqual([30, 60, 90]);
        expect(JSON.parse(asked[0].init.body as string)).toEqual({ tenant: 't' });
        expect(asked[0].init.headers).toMatchObject({ 'X-CSRF-TOKEN': 'token' });
        beating.stop();
    });

    it('stops while the page is hidden or nobody touches it, unless a video runs', async () => {
        const { beating } = await start();
        page.visibilityState = 'hidden';
        await vi.advanceTimersByTimeAsync(120_000);
        expect(asked).toHaveLength(1);
        page.visibilityState = 'visible';
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        const idle = asked.length;
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect(asked).toHaveLength(idle);
        beating.stop();

        asked = [];
        const watching = await start(() => true);
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect(asked).toHaveLength(21);
        watching.beating.stop();
    });

    it('counts someone reading in the page viewer, which tells the page nothing of them', async () => {
        const reading = await start();
        // Clicks and scrolls inside the viewer never reach the page; all it sees is where focus is.
        page.activeElement = { tagName: 'IFRAME' };
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect(asked).toHaveLength(21);
        // Not for ever: a quarter of an hour after the page was last touched.
        await vi.advanceTimersByTimeAsync(20 * 60_000);
        expect(asked).toHaveLength(30);
        reading.beating.stop();

        asked = [];
        const elsewhere = await start();
        page.focused = false;
        await vi.advanceTimersByTimeAsync(20 * 60_000);
        expect(asked).toHaveLength(10);
        elsewhere.beating.stop();
    });

    it('gives up once the server says the lesson is not theirs', async () => {
        status = 404;
        const { beating } = await start(() => true);
        await vi.advanceTimersByTimeAsync(120_000);

        expect(asked).toHaveLength(1);
        beating.stop();
    });
});
