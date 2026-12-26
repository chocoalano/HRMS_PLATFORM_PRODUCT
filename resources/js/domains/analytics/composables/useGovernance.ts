import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { analyticsRoutes } from '../api/routes';
import { emptyHold, holdBody, holdProblem, noteProblem, reasonProblem, yearsProblem } from '../schemas/audit';
import type { HoldDraft, RetentionLimits } from '../types';

type Problems<Field extends string> = Partial<Record<Field, string>>;

/** Writing a note beside a row of the trail. The row is not touched; the server adds the note. */
export function useCorrection(tenant: string) {
    const form = useForm({ tenant, kind: 'annotation', reason: '' });
    const problems = ref<Problems<'reason'>>({});

    function correct(event: number, done?: () => void) {
        const problem = reasonProblem(form.reason);
        problems.value = problem ? { reason: problem } : {};
        if (problem) {
            return;
        }
        form.post(analyticsRoutes.corrections(event), {
            preserveScroll: true,
            onSuccess: () => {
                form.reset('reason');
                done?.();
            },
        });
    }

    return { form, problems, correct };
}

/** Acknowledging or dismissing a finding, with the note that says how it was dealt with. */
export function useFindingDecision(tenant: string, finding: string) {
    const form = useForm({ tenant, note: '' });
    const problems = ref<Problems<'note'>>({});

    function decide(decision: 'acknowledge' | 'dismiss') {
        const problem = noteProblem(form.note);
        problems.value = problem ? { note: problem } : {};
        if (problem) {
            return;
        }
        form.transform((data) => ({ ...data, note: data.note.trim(), decision })).put(
            analyticsRoutes.anomaly(finding),
            {
                preserveScroll: true,
                onSuccess: () => form.reset('note'),
            },
        );
    }

    return { form, problems, decide };
}

/** How many years the rows of one category are kept. */
export function useRetentionRule(tenant: string, category: string, current: number | null, limits: RetentionLimits) {
    const form = useForm({ tenant, years: current === null ? '' : String(current) });
    const problem = ref<string | null>(null);

    function save() {
        problem.value = yearsProblem(form.years, limits);
        if (problem.value) {
            return;
        }
        form.transform((data) => ({ ...data, years: Number(data.years) })).put(
            analyticsRoutes.retentionRule(category),
            {
                preserveScroll: true,
            },
        );
    }

    return { form, problem, save };
}

/** Keeping rows from being counted as what could be let go. */
export function useHold(tenant: string, initial: Partial<HoldDraft> = {}) {
    const form = useForm({ tenant, ...emptyHold(initial) });
    const problems = ref<Problems<keyof HoldDraft>>({});

    function place(done?: () => void) {
        problems.value = holdProblem(form);
        if (Object.keys(problems.value).length > 0) {
            return;
        }
        form.transform((data) => ({ tenant: data.tenant, ...holdBody(data) })).post(analyticsRoutes.holds, {
            preserveScroll: true,
            onSuccess: () => {
                form.reset();
                done?.();
            },
        });
    }

    return { form, problems, place };
}

/** Letting a hold go, with the reason. */
export function useRelease(tenant: string) {
    const form = useForm({ tenant, reason: '' });
    const problems = ref<Problems<'reason'>>({});

    function release(hold: number, done?: () => void) {
        const problem = reasonProblem(form.reason);
        problems.value = problem ? { reason: problem } : {};
        if (problem) {
            return;
        }
        form.transform((data) => ({ ...data, reason: data.reason.trim() })).put(analyticsRoutes.hold(hold), {
            preserveScroll: true,
            onSuccess: () => {
                form.reset('reason');
                done?.();
            },
        });
    }

    return { form, problems, release };
}
