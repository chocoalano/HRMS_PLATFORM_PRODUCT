import { router } from '@inertiajs/vue3';
import { ref } from 'vue';

import { lmsRoutes } from '../api/lms';

type Fields = Record<string, string | number | boolean | null | number[]>;

/** The buttons of a course that send a form without a dialog of their own. */
export function useCourseActions(tenant: string, course: () => number) {
    const busy = ref(false);
    const asking = ref<{
        title: string;
        description: string;
        label: string;
        destructive: boolean;
        run: () => void;
    } | null>(null);

    const sent = {
        preserveScroll: true,
        preserveState: true,
        onStart: () => (busy.value = true),
        onFinish: () => {
            busy.value = false;
            asking.value = null;
        },
    };

    const post = (url: string, fields: Fields = {}) => router.post(url, { tenant, ...fields }, sent);
    const put = (url: string, fields: Fields) => router.put(url, { tenant, ...fields }, sent);
    const destroy = (url: string) => router.delete(url, { ...sent, data: { tenant } });

    return {
        busy,
        asking,
        confirm: (ask: NonNullable<typeof asking.value>) => (asking.value = ask),
        publish: () => post(lmsRoutes.publication(course())),
        moveLearners: (version: number) => post(lmsRoutes.versionMoves(course()), { version }),
        newVersion: () => post(lmsRoutes.versions(course())),
        discard: () => destroy(lmsRoutes.draft(course())),
        remove: () => destroy(lmsRoutes.course(course())),
        archive: (archived: boolean) => put(lmsRoutes.archival(course()), { archived }),
        moveChapter: (chapter: number, up: boolean) => put(lmsRoutes.chapterPosition(chapter), { up }),
        removeChapter: (chapter: number) => destroy(lmsRoutes.chapter(chapter)),
        moveLesson: (lesson: number, up: boolean) => put(lmsRoutes.lessonPosition(lesson), { up }),
        removeLesson: (lesson: number) => destroy(lmsRoutes.lesson(lesson)),
        removeRule: (rule: number) => destroy(lmsRoutes.rule(rule)),
        cancelEnrollment: (enrollment: number) => destroy(lmsRoutes.enrollment(enrollment)),
        grantAttempt: (enrollment: number, allowed: number) => post(lmsRoutes.extraAttempts(enrollment), { allowed }),
    };
}
