import { router, useForm } from '@inertiajs/vue3';
import { computed, ref, watch } from 'vue';

import { performanceRoutes } from '../api/performance';
import {
    calibrationDraft,
    calibrationPayload,
    calibrationProblems,
    type CalibrationDraft,
} from '../schemas/performance';
import type { ScoreRow } from '../types/performance';

type Problems = Record<string, string | undefined>;

/** Putting people on a cycle's committee and taking them off. */
export function useCommittee(tenant: string, cycle: () => number) {
    const form = useForm({ tenant, employee_id: '', all_departments: true, departments: [] as string[] });
    const problem = ref('');
    const removing = ref<{ id: number; name: string } | null>(null);
    const busy = ref(false);

    const error = computed(() => {
        const errors = form.errors as Problems;

        return problem.value || errors.employee_id || errors.departments || '';
    });

    function toggle(name: string, on: boolean) {
        form.departments = on ? [...form.departments, name] : form.departments.filter((one) => one !== name);
    }

    function save() {
        problem.value = '';
        if (!form.employee_id) problem.value = 'Pilih orangnya.';
        else if (!form.all_departments && !form.departments.length)
            problem.value = 'Pilih sekurangnya satu departemen, atau semua.';
        if (problem.value) return;
        form.transform((data) => ({
            tenant,
            employee_id: Number(data.employee_id),
            all_departments: data.all_departments,
            departments: data.all_departments ? [] : data.departments,
        })).post(performanceRoutes.committee(cycle()), {
            preserveScroll: true,
            onSuccess: () => {
                form.employee_id = '';
                form.departments = [];
                form.all_departments = true;
            },
        });
    }

    function remove() {
        const member = removing.value;
        if (!member) return;
        busy.value = true;
        router.delete(performanceRoutes.committeeMember(cycle(), member.id), {
            preserveScroll: true,
            data: { tenant },
            onFinish: () => {
                busy.value = false;
                removing.value = null;
            },
        });
    }

    return { form, error, removing, busy, toggle, save, remove };
}

/**
 * What the committee decides of one person, with why. What was typed is kept when another member has
 * saved in between, so that the refusal is read on the form it is about.
 */
export function useCalibrationForm(tenant: string, cycle: number, row: () => ScoreRow) {
    let from = calibrationDraft(row());
    const opened = ref(row().revision);
    const form = useForm({ tenant, ...from });
    const problems = ref<Record<string, string>>({});
    const errorOf = (field: string): string | undefined => problems.value[field] ?? (form.errors as Problems)[field];
    const outdated = computed(() => row().revision !== opened.value);
    const changed = () =>
        form.score !== from.score ||
        form.potential !== from.potential ||
        form.calibration_reason !== from.calibration_reason;

    function reload() {
        from = calibrationDraft(row());
        opened.value = row().revision;
        Object.assign(form, from);
        form.clearErrors();
        problems.value = {};
    }

    watch(
        () => row().revision,
        () => {
            if (!changed()) reload();
        },
    );

    function save() {
        const draft = form as unknown as CalibrationDraft;
        problems.value = calibrationProblems(draft);
        if (Object.keys(problems.value).length) return;
        const revision = opened.value;
        form.transform(() => ({ tenant, ...calibrationPayload(draft, revision) })).put(
            performanceRoutes.calibrate(cycle, row().employee_id),
            { preserveScroll: true, onSuccess: reload },
        );
    }

    return { form, errorOf, save, reload, outdated };
}

/** A manager saying what potential a report has. */
export function usePotential(tenant: string, cycle: () => number) {
    const refusal = ref('');
    const busy = ref(false);

    function rate(employee: number, potential: string) {
        refusal.value = '';
        router.put(
            performanceRoutes.potential(cycle(), employee),
            { tenant, potential: potential || null },
            {
                preserveScroll: true,
                onStart: () => (busy.value = true),
                onError: (errors: Record<string, string>) => (refusal.value = errors.potential ?? ''),
                onFinish: () => (busy.value = false),
            },
        );
    }

    return { refusal, busy, rate };
}

/** Saying one's result was read, once. */
export function useAcknowledgement(tenant: string, cycle: number) {
    const form = useForm({ tenant, response_text: '' });
    const asking = ref(false);
    const error = computed(() => (form.errors as Problems).response_text);

    function send() {
        form.post(performanceRoutes.acknowledgement(cycle), {
            preserveScroll: true,
            onFinish: () => (asking.value = false),
        });
    }

    return { form, asking, error, send };
}
