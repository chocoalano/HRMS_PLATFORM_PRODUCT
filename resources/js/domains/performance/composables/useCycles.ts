import { router, useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { performanceRoutes } from '../api/performance';
import { cycleDraft, cyclePayload, cycleProblems, type CycleDraft } from '../schemas/performance';
import type { CompetencyTarget, Cycle, CycleCompetency, CycleSettings } from '../types/performance';

type Problems = Record<string, string | undefined>;

export function useCycleForm(tenant: string, defaults: () => CycleSettings) {
    const form = useForm({ tenant, ...cycleDraft(null, defaults()) });
    const editing = ref(false);
    const problems = ref<Record<string, string>>({});
    const cycle = ref<Cycle | null>(null);
    let clientKey = '';

    const errorOf = (field: string): string | undefined => problems.value[field] ?? (form.errors as Problems)[field];
    const refusal = computed(() => (form.errors as Problems).status);
    /** Once opened, only the name, the last day and the cadence change. */
    const frozen = computed(() => cycle.value !== null && cycle.value.status !== 'draft');

    function open(found: Cycle | null = null) {
        cycle.value = found;
        clientKey = Math.random().toString(36).slice(2) + Date.now().toString(36);
        Object.assign(form, cycleDraft(found, defaults()));
        form.clearErrors();
        problems.value = {};
        editing.value = true;
    }

    function toggleScope(name: string, on: boolean) {
        form.scope_names = on ? [...form.scope_names, name] : form.scope_names.filter((one) => one !== name);
    }

    function save() {
        const draft = form as unknown as CycleDraft;
        problems.value = cycleProblems(draft);
        if (Object.keys(problems.value).length) return;
        const done = { preserveScroll: true, onSuccess: () => (editing.value = false) };
        const fields = cyclePayload(draft);
        if (cycle.value) {
            form.transform(() => ({ tenant, ...fields })).put(performanceRoutes.cycle(cycle.value.id), done);

            return;
        }
        form.transform(() => ({ tenant, ...fields, client_key: clientKey })).post(performanceRoutes.cycles, done);
    }

    return { form, editing, cycle, frozen, errorOf, refusal, open, toggleScope, save };
}

/** Moving a cycle on, adding and removing people, and throwing a draft away. */
export function useCycleActions(tenant: string, cycle: () => number) {
    const people = useForm({ tenant, employee_ids: [] as number[] });
    const advancing = ref(false);
    const adding = ref(false);
    const removing = ref<{ id: number; name: string } | null>(null);
    const discarding = ref(false);
    const busy = ref(false);
    const refusal = ref('');

    const peopleError = computed(() => (people.errors as Problems).employee_ids);

    const sent = {
        preserveScroll: true,
        onStart: () => {
            busy.value = true;
            refusal.value = '';
        },
        onError: (errors: Record<string, string>) =>
            (refusal.value = errors.status ?? errors.employee_ids ?? Object.values(errors)[0] ?? ''),
        onFinish: () => (busy.value = false),
    };

    function advance(status: string) {
        router.post(
            performanceRoutes.advancements(cycle()),
            { tenant, status },
            {
                ...sent,
                onSuccess: () => (advancing.value = false),
                onFinish: () => {
                    busy.value = false;
                    advancing.value = false;
                },
            },
        );
    }

    function addFromScope() {
        router.post(performanceRoutes.participants(cycle()), { tenant, from_scope: true }, sent);
    }

    function openPeople() {
        people.employee_ids = [];
        people.clearErrors();
        adding.value = true;
    }

    function addChosen() {
        people.post(performanceRoutes.participants(cycle()), {
            preserveScroll: true,
            onSuccess: () => (adding.value = false),
        });
    }

    function removePerson() {
        const person = removing.value;
        if (!person) return;
        router.delete(performanceRoutes.participant(cycle(), person.id), {
            ...sent,
            data: { tenant },
            onFinish: () => {
                busy.value = false;
                removing.value = null;
            },
        });
    }

    function discard() {
        router.delete(performanceRoutes.cycle(cycle()), {
            ...sent,
            data: { tenant },
            onFinish: () => {
                busy.value = false;
                discarding.value = false;
            },
        });
    }

    return {
        people,
        peopleError,
        advancing,
        adding,
        removing,
        discarding,
        busy,
        refusal,
        advance,
        addFromScope,
        openPeople,
        addChosen,
        removePerson,
        discard,
    };
}

export type ChoiceDraft = { competency_id: string; target: CompetencyTarget; target_name: string };

export function useCycleCompetencies(tenant: string, cycle: () => number, held: () => CycleCompetency[]) {
    const form = useForm({ tenant, items: [] as ChoiceDraft[] });
    const editing = ref(false);
    const problem = ref('');
    const error = computed(() => problem.value || (form.errors as Problems).items);

    function open() {
        form.items = held().map((one) => ({
            competency_id: String(one.competency_id),
            target: one.target,
            target_name: one.target_name,
        }));
        form.clearErrors();
        problem.value = '';
        editing.value = true;
    }

    const add = () => (form.items = [...form.items, { competency_id: '', target: 'all', target_name: '' }]);
    const drop = (place: number) => (form.items = form.items.filter((_, at) => at !== place));

    function save() {
        problem.value = form.items.some((one) => !one.competency_id || (one.target !== 'all' && !one.target_name))
            ? 'Lengkapi setiap baris: kompetensi, dan departemen atau jabatannya.'
            : '';
        if (problem.value) return;
        form.transform(({ tenant, items }) => ({
            tenant,
            items: items.map((one) => ({ ...one, competency_id: Number(one.competency_id) })),
        })).put(performanceRoutes.cycleCompetencies(cycle()), {
            preserveScroll: true,
            onSuccess: () => (editing.value = false),
        });
    }

    return { form, editing, error, open, add, drop, save };
}
