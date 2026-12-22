import { router, useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { performanceRoutes } from '../api/performance';
import { goalDraft, goalPayload, goalProblems, isNumber, typed, type GoalDraft } from '../schemas/performance';
import type { Goal, GoalLevel } from '../types/performance';

type Problems = Record<string, string | undefined>;

type Target = { cycle: number; level: GoalLevel; employee: number | null };

const key = () => Math.random().toString(36).slice(2) + Date.now().toString(36);

/** Writing, changing and removing goals. */
export function useGoalEditor(tenant: string) {
    const form = useForm({ tenant, ...goalDraft(null) });
    const editing = ref(false);
    const problems = ref<Record<string, string>>({});
    const removing = ref<Goal | null>(null);
    let goal: Goal | null = null;
    let target: Target = { cycle: 0, level: 'individual', employee: null };
    let clientKey = '';
    const level = ref<GoalLevel>('individual');
    const adding = ref(true);

    const errorOf = (field: string): string | undefined => problems.value[field] ?? (form.errors as Problems)[field];
    /** What no field of the form can put right. */
    const refusal = computed(() => (form.errors as Problems).plan ?? (form.errors as Problems).decision);

    function open(where: Target, found: Goal | null = null) {
        target = where;
        goal = found;
        level.value = where.level;
        adding.value = found === null;
        clientKey = key();
        Object.assign(form, goalDraft(found));
        form.clearErrors();
        problems.value = {};
        editing.value = true;
    }

    function save() {
        const draft = form as unknown as GoalDraft;
        problems.value = goalProblems(draft, target.level);
        if (Object.keys(problems.value).length) return;
        const done = { preserveScroll: true, onSuccess: () => (editing.value = false) };
        const fields = goalPayload(draft, target.level);
        if (goal) {
            const path = performanceRoutes.goal(goal.id);
            form.transform(() => ({ tenant, ...fields })).put(path, done);

            return;
        }
        form.transform(() => ({
            tenant,
            ...fields,
            cycle_id: target.cycle,
            level: target.level,
            department: target.level === 'department' ? draft.department : null,
            employee_id: target.employee,
            client_key: clientKey,
        })).post(performanceRoutes.goals, done);
    }

    function remove() {
        const found = removing.value;
        if (!found) return;
        router.delete(performanceRoutes.goal(found.id), {
            data: { tenant },
            preserveScroll: true,
            onFinish: () => (removing.value = null),
        });
    }

    return { form, editing, adding, level, errorOf, refusal, removing, open, save, remove };
}

/** Sending one's set, and answering someone's. */
export function usePlanActions(tenant: string) {
    const form = useForm({ tenant, employee_id: 0 });
    const answer = useForm({ tenant, approved: true, note: '' });
    const returning = ref(false);
    const problem = ref('');

    const refusal = computed(
        () =>
            (form.errors as Problems).plan ??
            (answer.errors as Problems).decision ??
            (answer.errors as Problems).plan ??
            '',
    );
    const noteError = computed(() => problem.value || (answer.errors as Problems).note);

    function submit(cycle: number, employee: number) {
        form.employee_id = employee;
        form.post(performanceRoutes.submission(cycle), { preserveScroll: true });
    }

    function askToReturn() {
        answer.note = '';
        answer.clearErrors();
        problem.value = '';
        returning.value = true;
    }

    function decide(cycle: number, employee: number, approved: boolean) {
        problem.value = !approved && !answer.note.trim() ? 'Tulis apa yang perlu diperbaiki.' : '';
        if (problem.value) return;
        answer.approved = approved;
        answer
            .transform(({ tenant, note }) => ({ tenant, approved, ...(note.trim() ? { note } : {}) }))
            .put(performanceRoutes.decision(cycle, employee), {
                preserveScroll: true,
                onSuccess: () => (returning.value = false),
            });
    }

    return { form, answer, returning, refusal, noteError, submit, askToReturn, decide };
}

/** Recording progress on one goal. */
export function useCheckin(tenant: string) {
    const form = useForm({
        tenant,
        note: '',
        values: [] as { measure_id: number; value: string }[],
        evidence: null as File | null,
        client_key: '',
    });
    const goal = ref<Goal | null>(null);
    const problem = ref('');
    const open = computed({ get: () => goal.value !== null, set: (now) => !now && (goal.value = null) });
    const errorOf = (field: string): string | undefined => (form.errors as Problems)[field];
    const valuesError = computed(() => problem.value || errorOf('values'));

    function ask(found: Goal) {
        form.note = '';
        form.evidence = null;
        form.client_key = key();
        form.values = found.measures.map((one) => ({ measure_id: one.id, value: '' }));
        form.clearErrors();
        problem.value = '';
        goal.value = found;
    }

    function save() {
        const found = goal.value;
        if (!found) return;
        const filled = form.values.filter((one) => one.value.trim() !== '');
        if (filled.some((one) => !isNumber(one.value))) problem.value = 'Nilai harus berupa angka.';
        else if (!filled.length && !form.note.trim()) problem.value = 'Isi sekurangnya satu nilai atau sebuah catatan.';
        else problem.value = '';
        if (problem.value) return;
        form.transform(({ tenant, note, evidence, client_key }) => ({
            tenant,
            client_key,
            values: filled.map((one) => ({ ...one, value: typed(one.value) })),
            ...(note.trim() ? { note } : {}),
            ...(evidence ? { evidence } : {}),
        })).post(performanceRoutes.checkins(found.id), {
            preserveScroll: true,
            forceFormData: true,
            onSuccess: () => (goal.value = null),
        });
    }

    return { form, goal, open, errorOf, valuesError, ask, save };
}
