import { useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { pipelineRoutes } from '../api/pipeline';
import { defaultCriteria, interviewProblems } from '../schemas/pipeline';
import { newKey } from '../schemas/requisition';
import type { Interview, InterviewDraft, Stage } from '../types/pipeline';

type Problems = Record<string, string | undefined>;

/** What an application's menu acts on. */
export type Movable = { id: number; version: number; name: string };

/** Sending an application to another stage, or recording that the candidate left. */
export function useMoves(tenant: string) {
    const form = useForm({ tenant, stage_id: 0, version: 0, reason: '' });
    /** What waits for a reason before it is sent. */
    const asking = ref<{ kind: 'reject' | 'withdraw'; of: Movable; stage?: Stage } | null>(null);
    /** The application being sent, so only its own menu waits. */
    const moving = ref<number | null>(null);
    const problem = ref('');

    const refusal = computed(() => (form.errors as Problems).action);
    const reasonError = computed(() => problem.value || (form.errors as Problems).reason);

    function send(of: Movable, url: string, stageId: number) {
        moving.value = of.id;
        form.stage_id = stageId;
        form.version = of.version;
        form.post(url, {
            preserveScroll: true,
            onSuccess: () => {
                asking.value = null;
            },
            onError: (errors) => {
                // What no reason can put right is said on the page instead.
                if ((errors as Problems).action) asking.value = null;
            },
            onFinish: () => {
                moving.value = null;
            },
        });
    }

    function open(kind: 'reject' | 'withdraw', of: Movable, stage?: Stage) {
        form.reason = '';
        form.clearErrors();
        problem.value = '';
        asking.value = { kind, of, stage };
    }

    function move(of: Movable, stage: Stage) {
        if (stage.kind === 'rejected') return open('reject', of, stage);
        form.reason = '';
        form.clearErrors();
        send(of, pipelineRoutes.moves(of.id), stage.id);
    }

    const withdraw = (of: Movable) => open('withdraw', of);

    function confirm() {
        const now = asking.value;
        if (!now) return;
        problem.value = now.kind === 'reject' && !form.reason.trim() ? 'Tulis alasan penolakannya.' : '';
        if (problem.value) return;
        if (now.kind === 'reject') send(now.of, pipelineRoutes.moves(now.of.id), now.stage?.id ?? 0);
        else send(now.of, pipelineRoutes.withdrawals(now.of.id), 0);
    }

    const close = () => (asking.value = null);

    return { form, asking, moving, refusal, reasonError, move, withdraw, confirm, close };
}

export type Moves = ReturnType<typeof useMoves>;

/** Renaming, adding, ordering and removing the stages of one requisition. */
export function useStages(tenant: string, requisition: () => number) {
    const form = useForm({ tenant, name: '' });
    const rename = useForm({ tenant, name: '' });
    const change = useForm({ tenant, stage_ids: [] as number[] });
    /** The stage whose name is being typed over. */
    const renaming = ref<number | null>(null);

    const refusal = computed(
        () =>
            (change.errors as Problems).action ??
            (rename.errors as Problems).action ??
            (form.errors as Problems).action,
    );

    function add() {
        if (!form.name.trim()) return form.setError('name', 'Isi nama tahapnya.');
        form.post(pipelineRoutes.stages(requisition()), {
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => {
                form.name = '';
            },
        });
    }

    function edit(stage: Stage) {
        rename.clearErrors();
        rename.name = stage.name;
        renaming.value = stage.id;
    }

    function save() {
        if (renaming.value === null) return;
        rename.put(pipelineRoutes.stage(requisition(), renaming.value), {
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => {
                renaming.value = null;
            },
        });
    }

    function order(ids: number[] | null) {
        if (!ids) return;
        change.clearErrors();
        change.stage_ids = ids;
        change.put(pipelineRoutes.stageOrder(requisition()), { preserveScroll: true, preserveState: true });
    }

    function remove(id: number) {
        change.clearErrors();
        change.delete(pipelineRoutes.stage(requisition(), id), { preserveScroll: true, preserveState: true });
    }

    return { form, rename, change, renaming, refusal, add, edit, save, order, remove };
}

/** Putting a candidate forward for a requisition. */
export function useApply(tenant: string) {
    const form = useForm({ tenant, requisition_id: 0, candidate_id: 0 });
    const refusal = computed(() => (form.errors as Problems).action);

    function apply(requisitionId: number, candidateId: number, done?: () => void) {
        form.clearErrors();
        form.requisition_id = requisitionId;
        form.candidate_id = candidateId;
        form.post(pipelineRoutes.applications, {
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => done?.(),
        });
    }

    return { form, refusal, apply };
}

function blankInterview(): InterviewDraft {
    return {
        date: '',
        starts: '',
        ends: '',
        place: '',
        note: '',
        criteria: defaultCriteria(),
        interviewers: [],
    };
}

export function useInterviewForm(tenant: string, application: () => number) {
    const form = useForm({ tenant, client_key: newKey(), ...blankInterview() });
    const problems = ref<Problems>({});

    function errorOf(field: keyof InterviewDraft): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    const refusal = computed(() => (form.errors as Problems).action);

    function start() {
        Object.assign(form, { client_key: newKey(), ...blankInterview() });
        problems.value = {};
        form.clearErrors();
    }

    function save(done: () => void) {
        problems.value = interviewProblems(form);
        if (Object.keys(problems.value).length) return;
        form.post(pipelineRoutes.interviews(application()), { preserveScroll: true, onSuccess: done });
    }

    return { form, errorOf, refusal, start, save };
}

/** Moving an interview to another time or place. */
export function useRescheduleForm(tenant: string) {
    const form = useForm({ tenant, date: '', starts: '', ends: '', place: '', note: '' });
    const problems = ref<Problems>({});

    function errorOf(field: 'date' | 'starts' | 'ends' | 'place' | 'note'): string | undefined {
        return problems.value[field] ?? (form.errors as Problems)[field];
    }

    const refusal = computed(() => (form.errors as Problems).action);

    function start(interview: Interview) {
        Object.assign(form, {
            date: interview.date,
            starts: interview.starts,
            ends: interview.ends,
            place: interview.place,
            note: interview.note,
        });
        problems.value = {};
        form.clearErrors();
    }

    function save(id: number, done: () => void) {
        // The rules of a new interview that speak of time and place.
        const whole = { ...form.data(), criteria: defaultCriteria(), interviewers: [1] };
        problems.value = interviewProblems(whole);
        if (Object.keys(problems.value).length) return;
        form.put(pipelineRoutes.interview(id), { preserveScroll: true, onSuccess: done });
    }

    return { form, errorOf, refusal, start, save };
}

/** Calling an interview off. */
export function useCallOff(tenant: string) {
    const form = useForm({ tenant });
    const asking = ref<number | null>(null);
    const refusal = computed(() => (form.errors as Problems).action);

    function confirm() {
        if (asking.value === null) return;
        form.delete(pipelineRoutes.interview(asking.value), {
            preserveScroll: true,
            onFinish: () => {
                asking.value = null;
            },
        });
    }

    return { form, asking, refusal, confirm };
}

export function useScorecardForm(tenant: string, interview: () => number, criteria: () => number) {
    const form = useForm({ tenant, scores: Array<number>(criteria()).fill(0), note: '' });
    const problem = ref('');
    const error = computed(() => problem.value || (form.errors as Problems).scores);
    /** Whether the person has been asked to look once more, as a scorecard cannot be changed. */
    const confirming = ref(false);

    function review() {
        form.clearErrors();
        problem.value = form.scores.every((score) => score >= 1) ? '' : 'Beri nilai setiap kriteria.';
        confirming.value = !problem.value;
    }

    function send(done: () => void) {
        form.post(pipelineRoutes.scorecard(interview()), {
            preserveScroll: true,
            onSuccess: done,
            onFinish: () => {
                confirming.value = false;
            },
        });
    }

    return { form, error, confirming, review, send };
}
