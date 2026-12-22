import { router, useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import { performanceRoutes } from '../api/performance';
import type { Competency } from '../types/performance';

type Problems = Record<string, string | undefined>;

const LEVELS = 5;

export function useCompetencies(tenant: string) {
    const form = useForm({ tenant, name: '', description: '', levels: Array<string>(LEVELS).fill('') });
    const editing = ref(false);
    const current = ref<number | null>(null);
    const archiving = ref<Competency | null>(null);
    const problems = ref<Record<string, string>>({});
    const errorOf = (field: string): string | undefined => problems.value[field] ?? (form.errors as Problems)[field];
    const asking = computed({ get: () => archiving.value !== null, set: (now) => !now && (archiving.value = null) });

    function open(found: Competency | null = null) {
        current.value = found?.id ?? null;
        form.name = found?.name ?? '';
        form.description = found?.description ?? '';
        form.levels = found ? [...found.levels] : Array<string>(LEVELS).fill('');
        form.clearErrors();
        problems.value = {};
        editing.value = true;
    }

    function save() {
        const found: Record<string, string> = {};
        if (!form.name.trim()) found.name = 'Isi nama kompetensinya.';
        if (form.levels.some((level) => !level.trim())) found.levels = 'Isi penjelasan untuk kelima tingkat.';
        problems.value = found;
        if (Object.keys(found).length) return;
        const done = { preserveScroll: true, onSuccess: () => (editing.value = false) };
        if (current.value === null) form.post(performanceRoutes.competencies, done);
        else form.put(performanceRoutes.competency(current.value), done);
    }

    function archive() {
        const found = archiving.value;
        if (!found) return;
        router.delete(performanceRoutes.competency(found.id), {
            data: { tenant },
            preserveScroll: true,
            onFinish: () => (archiving.value = null),
        });
    }

    return { form, editing, current, archiving, asking, errorOf, open, save, archive };
}
